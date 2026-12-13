# Tin Roof Rally

Meet the shuttle on a rooftop at sunset. Left and Right move between three receiving lanes. Up cycles the target lane. Watch the opponent at the far end, aim for an open lane and tap A as the shuttle reaches your feet. A blocked shot comes back. Your partner can save one missed return before you have to help. First to five wins. Start plays again. Select on the title switches between the learned partner and the rules partner.

[![Rally on the sunset court](captures/roof-rally-court.png)](captures/readme/4x/gallery/roof-rally-court.png)

Build the decision cartridge from the repository root with ca65 and ld65 on PATH. The builder trains its own small landing policy. All game logic and inference on cartridge are original 6502 assembly.

```bash
cli() { cargo run --quiet --release --manifest-path tools/tokens4nes-cli/Cargo.toml -- "$@"; }
cli build --target tin-roof --out-dir build
cli console-bench decisions
```

The partner reads the launch lane and wind pennant, both visible to the player. Two ordinal classifiers predict whether the landing reaches the center and the far lane. Integer perceptron updates use eight of the nine launch/wind combinations. The center launch in calm wind is reserved. The Rust builder compiles each classifier's three launch contributions and three wind contributions to signed bytes. The two tables occupy **12 bytes total** in the period MMC1 cartridge. The 6502 adds two signed contributions per boundary and counts nonnegative results. Every sum is within the signed-byte range. No language tokenizer, KV cache or transformer weights are used.

The learned partner predicts all nine simulated landings. The rules partner covers the original launch lane and covers five of nine. A rule that incorporates the wind can also solve all nine exactly. The experiment compares two visible partner behaviors in one game. It does not establish that learning is necessary or which version players prefer.

For ROM SHA-256 `cd6e2d2eed27864529fc1dafc4eea0b643392a810ee3c3bf729cba26895a0938`, controller runs finished winning and losing matches and started a fresh match in both modes. The hands-off learned route exercised all nine native decisions against the Rust oracle and finished at frame 1736; the rules route finished at 1150. Both scripted winning routes finished in under 820 frames. A corrupted policy must fail on its first disagreed decision. [Title](captures/readme/4x/gallery/roof-rally-title.png) and [winning screen](captures/readme/4x/gallery/roof-rally-ending.png).
