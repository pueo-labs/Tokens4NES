# Host-Only CRT Diorama Showcase (#143)

Classification: **host showcase only** (not on-hardware proof, not on-cartridge proof, and not a model parity tier). The unadorned native 256x240 capture remains canonical.

## 1. Strict Boundary

`tools/tokens4nes-cli/src/crt_diorama.rs` is an exploratory pure-Rust host-side presentation tool built on the existing `tokens4nes-cli` PNG codec and SHA-256 capture manifest path:

- **Zero cartridge changes:** `src/`, `examples/`, `cfg/`, all built ROM digests, active 256x240 display assets, model inference, and gameplay stay 100% untouched.
- **Zero new dependencies or frameworks:** uses only existing `tokens4nes-cli` crates (`flate2`, `sha2`, `serde`, `serde_json`), zero Python, zero webcam tracking, and zero external GUI frameworks.
- **Exact canonical baseline:** defaults to the committed Midnight Signal title capture [midnight-signal.png](captures/readme/midnight-signal.png) verified against [docs/captures/readme/manifest.json](captures/readme/manifest.json) (`midnight_signal_sxrom.nes`, frame `210`, `256x240`, PNG SHA-256 `531b300b81030d2096db36720b81a624b82f6de37c370c92b36c94ab055da86b`, ROM SHA-256 `1039435f1d71cdf908b33527b8cfcf73ee3794e162f87dc26d3f6fc77bdbd942`, native RGB24 SHA-256 `905a72b3b972b13e8a9dc4aac83210b59fe092910f2e9d231dbd51ea3a59239b`). Any other manifest scene (`--scene <name>`) or explicit verified capture (`--input <png> --expected-sha256 <64-hex>`) is also supported.

## 2. Layered Surround Parallax & Pixel-Exact Toggle

Both `diorama` and `pixel_exact` modes render onto the exact same canvas size (`384*scale x 336*scale`, default `768x672` at `2x`) with the exact same active NES viewport rectangle (`x = 64*scale`, `y = 48*scale`, `w = 256*scale`, `h = 240*scale`), preserving the native `256:240` pixel grid and aspect ratio with zero viewport jump on toggle.

| Plane | Depth (`z`) | Horizontal Shift at `|yaw| = 1.0` | Active 256x240 Pixels Touched |
| --- | ---: | ---: | ---: |
| Room wall and desk | `-1.00` | `+12.0` native px | `0` |
| CRT rear housing and cast shadow | `-0.55` | `+6.5` native px | `0` |
| Molded CRT bezel, recess, speaker grille, LED | `-0.25` | `+3.0` native px | `0` |
| Active NES 256x240 frame (canonical payload) | `0.00` | `0.0` native px | Bit-for-bit identical |
| Smoked-glass overscan collar and specular rim | `+0.35` | `-4.5` native px | `0` |

- **Diorama mode:** renders the five shallow head-coupled parallax planes strictly outside the active 256x240 aperture, then blits the integer-upscaled canonical frame into the active viewport and verifies zero pixel difference post-render.
- **Pixel-exact view toggle:** switches to `pixel_exact` mode at the identical canvas size and viewport coordinates, replacing all surround layers with neutral black matte (`#000000`) and ignoring parallax input so the canonical NES frame can be A/B inspected without any shift, crop, or surround ornament.
- **Readability guard:** confirms active-region luminance delta is `0.0` and keeps the immediate overscan collar subdued (measured mean luminance `20.58 / 255.0` against the `65.0` ceiling on Midnight Signal).

## 3. Commands

Verify the canonical frame hash, active-region invariance, multi-layer surround parallax, readability guard, bounded input clamping, and all six fail-closed negative controls:

```sh
cargo t4n crt-diorama check
```

Add `--json` for structured JSON telemetry, or `--scene <name>` (for example `nib-midnight-desk`, `pulse-deck`, `turtle`, `low-water`, `idea-forge`) and `--scale <1..4>`.

Render deterministic `diorama-left.png`, `diorama-center.png`, `diorama-right.png`, `pixel-exact.png`, `comparison-strip.png` (`left | center | right | pixel-exact` at matching size and aspect), `canonical-native.png`, and `manifest.json` (labeled `host showcase`) into `build/crt-diorama/`:

```sh
cargo t4n crt-diorama render --out-dir build/crt-diorama
```

Run an interactive bounded keyboard/pointer JSONL host session (mirroring `cargo t4n player`, strictly clamped to `[-1.0, 1.0]` with `key`, `pointer`, `set_pose`, `toggle_pixel_exact`, `set_mode`, `snapshot`, and `leave`):

```sh
cargo t4n crt-diorama session
```

## 4. Planted Fail-Closed Negative Controls

Both `cargo t4n crt-diorama check` and `cargo test` execute six planted negative controls:

1. **NC1 (`NC1_tampered_source_frame`):** rejects both a 1-bit corruption of the source PNG bytes and a 1-pixel re-encoded PNG on SHA-256 mismatch.
2. **NC2 (`NC2_active_region_bleed_pixel_exact`):** rejects both a 1-subpixel and a whole-native-pixel mutation inside the active 256x240 viewport in `pixel_exact` mode.
3. **NC3 (`NC3_active_region_bleed_diorama`):** rejects a simulated 1-channel glass/bezel bleed inside the active 256x240 viewport in `diorama` mode.
4. **NC4 (`NC4_flat_surround_no_parallax`):** rejects a flat static surround with zero parallax difference across `left`, `center`, and `right`.
5. **NC5 (`NC5_viewport_shift_on_toggle`):** rejects a 1-pixel active viewport shift between `diorama` and `pixel_exact` geometries.
6. **NC6 (`NC6_unbounded_input_rejection`):** rejects `NaN`, out-of-range pose (`|yaw| > 1.0`), non-finite or zero-canvas pointer coordinates, and unsupported keys without mutating prior valid pose state.
