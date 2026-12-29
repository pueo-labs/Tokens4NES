//! Exploratory host-only CRT diorama showcase around an unchanged NES 256x240 frame (#143).
//!
//! Classification: host showcase only (NOT on-hardware proof, NOT on-cartridge proof).
//! Strict boundary: host-side Rust tooling only. Native 6502 assembly, ROMs, active
//! 256x240 display assets, model inference, and gameplay remain completely untouched.
//!
//! Features:
//! - Exact canonical frame SHA-256 verification against `docs/captures/readme/manifest.json`
//!   (or an explicit `--expected-sha256` digest), plus exact native 256x240 RGB24 digest.
//! - Shallow 5-plane head-coupled parallax strictly outside the active 256x240 viewport:
//!   room wall and desk (`z = -1.0`), CRT rear housing (`z = -0.55`), molded bezel with
//!   recess, grille, and LED (`z = -0.25`), immutable active NES frame (`z = 0.0`), and
//!   foreground smoked-glass overscan rim with specular highlight (`z = +0.35`).
//! - Fixed deterministic `left`, `center`, `right` captures, matching-size `pixel-exact`
//!   view toggle, and side-by-side comparison strip.
//! - Bounded keyboard and pointer parallax controller (`yaw`, `pitch` clamped to `[-1, 1]`)
//!   with a pure-Rust JSONL interactive host session.
//! - Six fail-closed planted negative controls covering source frame tampering, active
//!   region bleed in pixel-exact and diorama modes, flat/no-parallax surround, viewport
//!   shift on toggle, and invalid/unbounded input rejection.

use crate::nes2::sha256_hex;
use crate::save::{png_decode, png_encode, upscale};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

pub const NATIVE_W: usize = 256;
pub const NATIVE_H: usize = 240;
pub const DEFAULT_SCENE: &str = "midnight-signal";
pub const DEFAULT_SCALE: usize = 2;
pub const CLASSIFICATION: &str = "host showcase";

const PAD_X_NATIVE: usize = 64;
const PAD_Y_NATIVE: usize = 48;

// Head-coupled parallax horizontal/vertical amplitudes in native pixels at |yaw|=1, |pitch|=1.
// Negative z (behind screen plane) shifts with viewer movement; positive z (in front) shifts
// opposite viewer movement; active NES frame (z = 0) never moves.
const ROOM_SHIFT_X: f32 = 12.0;
const ROOM_SHIFT_Y: f32 = 7.0;
const HOUSING_SHIFT_X: f32 = 6.5;
const HOUSING_SHIFT_Y: f32 = 3.8;
const BEZEL_SHIFT_X: f32 = 3.0;
const BEZEL_SHIFT_Y: f32 = 1.8;
const GLASS_SHIFT_X: f32 = -4.5;
const GLASS_SHIFT_Y: f32 = -2.6;

/// Neutral matte surround color in Pixel-Exact mode.
pub const PIXEL_EXACT_MATTE: [u8; 3] = [0, 0, 0];

/// Maximum mean luminance (0..255) permitted in the immediate bezel collar around the
/// active NES viewport so the diorama surround never washes out frame readability.
pub const MAX_COLLAR_LUMA: f32 = 65.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewMode {
    Diorama,
    PixelExact,
}

impl ViewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Diorama => "diorama",
            Self::PixelExact => "pixel_exact",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewPose {
    pub yaw: f32,
    pub pitch: f32,
}

impl ViewPose {
    pub const LEFT: Self = Self {
        yaw: -1.0,
        pitch: 0.0,
    };
    pub const CENTER: Self = Self {
        yaw: 0.0,
        pitch: 0.0,
    };
    pub const RIGHT: Self = Self {
        yaw: 1.0,
        pitch: 0.0,
    };

    pub fn validated(yaw: f32, pitch: f32) -> Result<Self, String> {
        if !yaw.is_finite() || !pitch.is_finite() {
            return Err("view pose yaw and pitch must be finite".into());
        }
        if !(-1.0..=1.0).contains(&yaw) || !(-1.0..=1.0).contains(&pitch) {
            return Err(format!(
                "view pose out of bounds: yaw={yaw}, pitch={pitch} (expected -1.0..=1.0)"
            ));
        }
        Ok(Self { yaw, pitch })
    }

    pub fn clamped(yaw: f32, pitch: f32) -> Result<Self, String> {
        if !yaw.is_finite() || !pitch.is_finite() {
            return Err("view pose coordinates must be finite".into());
        }
        Ok(Self {
            yaw: yaw.clamp(-1.0, 1.0),
            pitch: pitch.clamp(-1.0, 1.0),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl ViewportRect {
    #[inline]
    pub fn contains(&self, x: usize, y: usize) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DioramaGeometry {
    pub scale: usize,
    pub canvas_w: usize,
    pub canvas_h: usize,
    pub viewport: ViewportRect,
}

impl DioramaGeometry {
    pub fn new(scale: usize) -> Result<Self, String> {
        if !(1..=4).contains(&scale) {
            return Err(format!("scale must be in 1..=4, got {scale}"));
        }
        let active_w = NATIVE_W * scale;
        let active_h = NATIVE_H * scale;
        let pad_x = PAD_X_NATIVE * scale;
        let pad_y = PAD_Y_NATIVE * scale;
        Ok(Self {
            scale,
            canvas_w: active_w + 2 * pad_x,
            canvas_h: active_h + 2 * pad_y,
            viewport: ViewportRect {
                x: pad_x,
                y: pad_y,
                width: active_w,
                height: active_h,
            },
        })
    }
}

#[derive(Clone, Debug)]
pub struct CanonicalFrame {
    pub scene: String,
    pub source_file: String,
    pub title: String,
    pub rom: Option<String>,
    pub rom_sha256: Option<String>,
    pub frame_number: Option<u64>,
    pub png_bytes: Vec<u8>,
    pub png_sha256: String,
    pub rgb: Vec<u8>,
    pub rgb_sha256: String,
}

#[derive(Clone, Debug)]
pub struct CanonicalSourceMeta {
    pub scene: String,
    pub source_file: String,
    pub title: String,
    pub rom: Option<String>,
    pub rom_sha256: Option<String>,
    pub frame_number: Option<u64>,
}

/// Verify canonical PNG bytes against an expected 64-hex SHA-256 and exact 256x240 RGB24 grid.
pub fn verify_canonical_png_bytes(
    meta: CanonicalSourceMeta,
    png_bytes: Vec<u8>,
    expected_png_sha256: &str,
) -> Result<CanonicalFrame, String> {
    if expected_png_sha256.len() != 64
        || !expected_png_sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(format!(
            "expected_png_sha256 must be 64 lowercase hex characters, got '{expected_png_sha256}'"
        ));
    }
    let actual_png_sha256 = sha256_hex(&png_bytes);
    if actual_png_sha256 != expected_png_sha256 {
        return Err(format!(
            "canonical frame SHA-256 mismatch for {}: got {actual_png_sha256}, expected {expected_png_sha256}",
            meta.source_file
        ));
    }
    let (w, h, rgb) = png_decode(&png_bytes)?;
    if (w, h) != (NATIVE_W, NATIVE_H) || rgb.len() != NATIVE_W * NATIVE_H * 3 {
        return Err(format!(
            "canonical NES capture must be exact {}x{}, got {w}x{h}",
            NATIVE_W, NATIVE_H
        ));
    }
    let rgb_sha256 = sha256_hex(&rgb);
    Ok(CanonicalFrame {
        scene: meta.scene,
        source_file: meta.source_file,
        title: meta.title,
        rom: meta.rom,
        rom_sha256: meta.rom_sha256,
        frame_number: meta.frame_number,
        png_bytes,
        png_sha256: actual_png_sha256,
        rgb,
        rgb_sha256,
    })
}

fn manifest_entries(manifest: &Value) -> Vec<&Value> {
    let mut entries = Vec::new();
    for key in ["images", "village_endings", "verified_elsewhere"] {
        if let Some(arr) = manifest[key].as_array() {
            entries.extend(arr.iter());
        }
    }
    for key in ["player_guide", "comet_gate"] {
        if manifest[key].is_object() {
            entries.push(&manifest[key]);
        }
    }
    entries
}

/// Load and SHA-256-verify an established canonical NES capture from `docs/captures/readme/manifest.json`.
pub fn load_canonical_from_manifest(root: &Path, scene: &str) -> Result<CanonicalFrame, String> {
    let manifest_path = root.join(crate::readme_captures::DIR).join("manifest.json");
    let text = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let manifest: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", manifest_path.display()))?;

    let entry = manifest_entries(&manifest)
        .into_iter()
        .find(|e| {
            let Some(file) = e["file"].as_str() else {
                return false;
            };
            let stem = Path::new(file)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            let fname = Path::new(file)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            scene == file || scene == fname || scene == stem
        })
        .ok_or_else(|| {
            format!(
                "scene '{scene}' not found in {} (try 'midnight-signal', 'nib-midnight-desk', 'pulse-deck', 'turtle', 'low-water', 'idea-forge')",
                manifest_path.display()
            )
        })?;

    let file = entry["file"]
        .as_str()
        .ok_or("manifest entry missing 'file'")?;
    let expected_sha = entry["png_sha256"]
        .as_str()
        .ok_or("manifest entry missing 'png_sha256'")?;
    let title = entry["title"].as_str().unwrap_or(scene);
    let rom = entry["rom"].as_str().map(str::to_owned);
    let rom_sha256 = entry["rom_sha256"].as_str().map(str::to_owned);
    let frame_number = entry["frame"].as_u64();

    let png_path = root.join(file);
    let png_bytes = fs::read(&png_path).map_err(|e| format!("{}: {e}", png_path.display()))?;
    verify_canonical_png_bytes(
        CanonicalSourceMeta {
            scene: scene.to_string(),
            source_file: file.to_string(),
            title: title.to_string(),
            rom,
            rom_sha256,
            frame_number,
        },
        png_bytes,
        expected_sha,
    )
}

/// Load and SHA-256-verify an explicit canonical 256x240 PNG file.
pub fn load_canonical_from_file(
    path: &Path,
    expected_png_sha256: &str,
) -> Result<CanonicalFrame, String> {
    let png_bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let label = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("custom-frame");
    verify_canonical_png_bytes(
        CanonicalSourceMeta {
            scene: label.to_string(),
            source_file: path.display().to_string(),
            title: label.to_string(),
            rom: None,
            rom_sha256: None,
            frame_number: None,
        },
        png_bytes,
        expected_png_sha256,
    )
}

// ---------------------------------------------------------------------------
// Shallow 5-Plane CRT Diorama Renderer (Pure Rust, Deterministic)
// ---------------------------------------------------------------------------

#[inline]
fn clamp_u8(v: f32) -> u8 {
    v.clamp(0.0, 255.0).round() as u8
}

#[inline]
fn blend_rgb(base: [u8; 3], fg: [u8; 3], alpha: f32) -> [u8; 3] {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    [
        clamp_u8(f32::from(base[0]) * inv + f32::from(fg[0]) * a),
        clamp_u8(f32::from(base[1]) * inv + f32::from(fg[1]) * a),
        clamp_u8(f32::from(base[2]) * inv + f32::from(fg[2]) * a),
    ]
}

#[inline]
fn add_rgb(base: [u8; 3], delta: [f32; 3]) -> [u8; 3] {
    [
        clamp_u8(f32::from(base[0]) + delta[0]),
        clamp_u8(f32::from(base[1]) + delta[1]),
        clamp_u8(f32::from(base[2]) + delta[2]),
    ]
}

#[inline]
fn rgb_luma(c: [u8; 3]) -> f32 {
    0.2126 * f32::from(c[0]) + 0.7152 * f32::from(c[1]) + 0.0722 * f32::from(c[2])
}

/// Signed distance to an axis-aligned rounded rectangle centered at the origin.
#[inline]
fn rounded_rect_sdf(x: f32, y: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = x.abs() - (half_w - radius);
    let qy = y.abs() - (half_h - radius);
    let out_dist = qx.max(0.0).hypot(qy.max(0.0));
    let in_dist = qx.max(qy).min(0.0);
    out_dist + in_dist - radius
}

/// Sample average RGB along the 4-pixel outer perimeter of the canonical NES frame
/// to cast a subtle phosphor bounce onto the recessed bezel wall (strictly outside active rect).
fn perimeter_bounce_color(rgb: &[u8]) -> [f32; 3] {
    let mut sum = [0.0f64; 3];
    let mut count = 0u64;
    for y in 0..NATIVE_H {
        for x in 0..NATIVE_W {
            if !(4..NATIVE_W - 4).contains(&x) || !(4..NATIVE_H - 4).contains(&y) {
                let i = (y * NATIVE_W + x) * 3;
                sum[0] += f64::from(rgb[i]);
                sum[1] += f64::from(rgb[i + 1]);
                sum[2] += f64::from(rgb[i + 2]);
                count += 1;
            }
        }
    }
    let denom = count.max(1) as f64;
    // Keep a faint cool CRT ambient floor even for dark border frames like Midnight Signal.
    [
        ((sum[0] / denom) as f32).max(16.0),
        ((sum[1] / denom) as f32).max(26.0),
        ((sum[2] / denom) as f32).max(42.0),
    ]
}

fn sample_room(rx: f32, ry: f32) -> [u8; 3] {
    if ry >= 136.0 {
        // Dark walnut desk plane with subtle horizontal grain and front lip.
        let depth = ((ry - 136.0) / 36.0).clamp(0.0, 1.0);
        let grain = ((rx * 0.14 + (ry * 0.45).sin() * 1.5).sin() * 0.5 + 0.5) * 4.5;
        let mut r = 38.0 - depth * 14.0 + grain;
        let mut g = 27.0 - depth * 10.0 + grain * 0.7;
        let mut b = 21.0 - depth * 8.0 + grain * 0.5;
        // Front bevel edge of the desk.
        if (ry - 157.0).abs() < 1.2 {
            r += 9.0;
            g += 7.0;
            b += 5.0;
        } else if ry > 158.0 {
            r *= 0.55;
            g *= 0.55;
            b *= 0.55;
        }
        return [clamp_u8(r), clamp_u8(g), clamp_u8(b)];
    }

    // Dim late-night studio wall with vertical acoustic slats so room parallax reads clearly.
    let v_grad = ((ry + 168.0) / 304.0).clamp(0.0, 1.0);
    let mut r = 17.0 + (1.0 - v_grad) * 7.0;
    let mut g = 21.0 + (1.0 - v_grad) * 8.0;
    let mut b = 30.0 + (1.0 - v_grad) * 11.0;

    // Periodic vertical wall slat seams every 24 native px.
    let slat_phase = rx.rem_euclid(24.0);
    if slat_phase < 2.2 {
        r -= 5.0;
        g -= 5.5;
        b -= 7.0;
    } else if slat_phase < 4.0 {
        r += 2.5;
        g += 3.0;
        b += 4.0;
    }

    // Subtle upper wall shelf trim.
    if (ry - (-132.0)).abs() < 2.5 {
        r += 8.0;
        g += 7.0;
        b += 6.0;
    } else if ry > -129.5 && ry < -123.0 {
        r -= 4.0;
        g -= 4.5;
        b -= 5.5;
    }

    // Warm desk-lamp ambient wash on the upper-left wall.
    let lamp_dist = (rx + 156.0).hypot(ry + 108.0);
    let lamp_glow = (1.0 - lamp_dist / 210.0).clamp(0.0, 1.0).powi(2);
    r += lamp_glow * 34.0;
    g += lamp_glow * 22.0;
    b += lamp_glow * 9.0;

    [clamp_u8(r), clamp_u8(g), clamp_u8(b)]
}

fn composite_surround_pixel(nx: f32, ny: f32, pose: ViewPose, bounce: [f32; 3]) -> [u8; 3] {
    // Plane 0: Back room wall & desk (z = -1.0)
    let rx = nx - pose.yaw * ROOM_SHIFT_X;
    let ry = ny - pose.pitch * ROOM_SHIFT_Y;
    let mut col = sample_room(rx, ry);

    // Plane 1: CRT rear housing & cast shadow (z = -0.55)
    let hx = nx - pose.yaw * HOUSING_SHIFT_X;
    let hy = ny - pose.pitch * HOUSING_SHIFT_Y;
    let shadow_sdf = rounded_rect_sdf(hx - 4.0, hy - 5.0, 174.0, 158.0, 18.0);
    if shadow_sdf < 10.0 {
        let shadow_alpha = ((10.0 - shadow_sdf) / 14.0).clamp(0.0, 0.58);
        col = blend_rgb(col, [4, 5, 8], shadow_alpha);
    }

    let housing_sdf = rounded_rect_sdf(hx, hy, 169.0, 153.0, 16.0);
    if housing_sdf <= 0.0 {
        let flank_shade = ((hx / 169.0) * -6.0 + (hy / 153.0) * -5.0).clamp(-8.0, 8.0);
        let mut h_col = add_rgb([23, 26, 33], [flank_shade, flank_shade, flank_shade * 1.1]);
        // Subtle ventilation louvers along outer rear housing flanks.
        if hx.abs() > 158.0 && hy.abs() < 95.0 && (hy.rem_euclid(6.0)) < 2.2 {
            h_col = blend_rgb(h_col, [10, 12, 16], 0.72);
        }
        col = h_col;
    }

    // Plane 2: Molded CRT bezel & inner recess (z = -0.25)
    let bx = nx - pose.yaw * BEZEL_SHIFT_X;
    let by = ny - pose.pitch * BEZEL_SHIFT_Y;
    let bezel_outer = rounded_rect_sdf(bx, by, 162.0, 147.0, 14.0);
    if bezel_outer <= 0.0 {
        // Vertical studio light gradient across molded front plastic.
        let grad = ((by + 147.0) / 294.0).clamp(0.0, 1.0);
        let mut b_col = [
            clamp_u8(46.0 - grad * 16.0),
            clamp_u8(50.0 - grad * 17.0),
            clamp_u8(59.0 - grad * 18.0),
        ];

        // Raised chamfer ridge around outer bezel perimeter with smooth directional shading.
        if bezel_outer > -4.5 {
            let rim_dot = (bx / 162.0) * -0.707 + (by / 147.0) * -0.707;
            let rim_factor = (rim_dot * 13.0).clamp(-10.0, 12.0);
            b_col = add_rgb(b_col, [rim_factor, rim_factor, rim_factor * 1.05]);
        }

        // Inner stepped bevel around the recessed tube well.
        let recess_sdf = rounded_rect_sdf(bx, by, 143.0, 134.0, 7.0);
        if recess_sdf <= 0.0 {
            let wall_depth = (-recess_sdf / 12.0).clamp(0.0, 1.0);
            b_col = blend_rgb(b_col, [15, 18, 24], 0.55 + wall_depth * 0.35);
            // Directional light hitting the inner chamfer edge opposite the light source.
            let light_x = -0.6 + 0.35 * pose.yaw;
            let light_y = -0.7 + 0.25 * pose.pitch;
            let edge_dot = (bx / 143.0) * light_x + (by / 134.0) * light_y;
            if edge_dot < -0.25 {
                let spec = ((-edge_dot - 0.25) * 20.0).clamp(0.0, 14.0);
                b_col = add_rgb(b_col, [spec, spec * 1.05, spec * 1.15]);
            }
            // Subtle ambient phosphor bounce from the active frame's outer perimeter.
            let bounce_strength = (1.0 - ((-recess_sdf) / 14.0).clamp(0.0, 1.0)) * 0.14;
            b_col = blend_rgb(
                b_col,
                [
                    clamp_u8(bounce[0]),
                    clamp_u8(bounce[1]),
                    clamp_u8(bounce[2]),
                ],
                bounce_strength,
            );
        } else if recess_sdf < 2.2 {
            // Crisp dark parting groove between flat front face and chamfered recess.
            b_col = blend_rgb(b_col, [11, 13, 18], 0.65);
        }

        // Lower-left vintage speaker grille slits.
        if (-144.0..=-96.0).contains(&bx) && (136.5..=142.5).contains(&by) {
            let slot = (bx + 144.0).rem_euclid(4.5);
            if slot < 2.0 {
                b_col = [11, 13, 17];
            } else if slot < 2.8 {
                b_col = add_rgb(b_col, [5.0, 5.5, 6.0]);
            }
        }

        // Bottom-center recessed badge plate.
        if bx.abs() <= 28.0 && (137.0..=142.0).contains(&by) {
            b_col = if bx.abs() > 26.5 || by < 137.8 || by > 141.2 {
                [21, 24, 30]
            } else {
                [56, 62, 74]
            };
        }

        // Lower-right recessed power LED and subtle bezel halo (far from active screen).
        let led_dist = (bx - 118.0).hypot(by - 139.5);
        if led_dist < 2.2 {
            b_col = [96, 224, 152];
        } else if led_dist < 7.5 {
            let halo = (1.0 - led_dist / 7.5).powi(2) * 0.42;
            b_col = blend_rgb(b_col, [64, 196, 128], halo);
        }

        // Two subtle tactile adjustment dial ticks to the right of the LED.
        for dial_x in [130.0f32, 138.0f32] {
            let d = (bx - dial_x).hypot(by - 139.5);
            if d < 2.3 {
                b_col = [20, 23, 29];
            } else if d < 3.1 {
                b_col = add_rgb(b_col, [6.0, 6.5, 7.0]);
            }
        }

        col = b_col;
    }

    // Plane 4: Foreground smoked-glass overscan collar & specular rim (z = +0.35).
    // Strictly outside the active 256x240 aperture (|nx| <= 128, |ny| <= 120).
    let collar_outer = rounded_rect_sdf(nx, ny, 137.0, 129.0, 4.0);
    if collar_outer <= 0.0 {
        let gx = nx - pose.yaw * GLASS_SHIFT_X;
        let gy = ny - pose.pitch * GLASS_SHIFT_Y;

        // Smoked glass overscan surround immediately framing the active NES aperture.
        col = blend_rgb(col, [9, 11, 16], 0.78);

        // Thin inner glass lip bevel right along the collar perimeter.
        if collar_outer > -2.5 {
            let lip_alpha = ((collar_outer + 2.5) / 2.5).clamp(0.0, 1.0) * 0.35;
            col = blend_rgb(col, [62, 74, 92], lip_alpha);
        }

        // Moving diagonal specular reflection gliding across the glass collar as pose shifts.
        let diag_primary = ((gx * 0.62 + gy * 0.78) + 46.0).abs();
        let glint_a = (1.0 - diag_primary / 24.0).clamp(0.0, 1.0).powi(2);
        let diag_secondary = ((gx * 0.62 + gy * 0.78) - 72.0).abs();
        let glint_b = (1.0 - diag_secondary / 16.0).clamp(0.0, 1.0).powi(2) * 0.55;
        let glint = (glint_a + glint_b) * 0.28;
        if glint > 0.005 {
            col = blend_rgb(col, [145, 172, 210], glint);
        }
    }

    col
}

/// Render a matching-size frame in either `Diorama` or `PixelExact` mode, then verify
/// post-render that the active 256x240 region is bit-for-bit identical to `canonical`.
pub fn render_frame(
    canonical: &CanonicalFrame,
    geom: &DioramaGeometry,
    mode: ViewMode,
    pose: ViewPose,
) -> Result<Vec<u8>, String> {
    let pose = ViewPose::validated(pose.yaw, pose.pitch)?;
    let mut canvas = vec![0u8; geom.canvas_w * geom.canvas_h * 3];

    match mode {
        ViewMode::PixelExact => {
            // Uniform neutral matte outside the active viewport.
            if PIXEL_EXACT_MATTE != [0, 0, 0] {
                for px in canvas.as_chunks_mut::<3>().0 {
                    *px = PIXEL_EXACT_MATTE;
                }
            }
        }
        ViewMode::Diorama => {
            let bounce = perimeter_bounce_color(&canonical.rgb);
            let cx = geom.viewport.x as f32 + geom.viewport.width as f32 * 0.5;
            let cy = geom.viewport.y as f32 + geom.viewport.height as f32 * 0.5;
            let inv_scale = 1.0 / geom.scale as f32;
            for y in 0..geom.canvas_h {
                for x in 0..geom.canvas_w {
                    if geom.viewport.contains(x, y) {
                        continue;
                    }
                    let nx = (x as f32 + 0.5 - cx) * inv_scale;
                    let ny = (y as f32 + 0.5 - cy) * inv_scale;
                    let col = composite_surround_pixel(nx, ny, pose, bounce);
                    let idx = (y * geom.canvas_w + x) * 3;
                    canvas[idx..idx + 3].copy_from_slice(&col);
                }
            }
        }
    }

    // Final locked pass: blit exact integer-upscaled canonical 256x240 RGB into viewport.
    let upscaled = if geom.scale == 1 {
        canonical.rgb.clone()
    } else {
        upscale(NATIVE_W, NATIVE_H, &canonical.rgb, geom.scale)
    };
    let row_bytes = geom.viewport.width * 3;
    for dy in 0..geom.viewport.height {
        let src_start = dy * row_bytes;
        let dst_start = ((geom.viewport.y + dy) * geom.canvas_w + geom.viewport.x) * 3;
        canvas[dst_start..dst_start + row_bytes]
            .copy_from_slice(&upscaled[src_start..src_start + row_bytes]);
    }

    // Fail-closed post-render invariant check.
    verify_active_region_exact(&canvas, geom, canonical, mode.as_str())?;
    if mode == ViewMode::PixelExact {
        verify_pixel_exact_surround(&canvas, geom)?;
    }

    Ok(canvas)
}

// ---------------------------------------------------------------------------
// Active-Region Invariance, Surround Depth, and Readability Verification
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct ActiveRegionProof {
    pub mode: String,
    pub viewport: ViewportRect,
    pub scale: usize,
    pub diff_pixels: usize,
    pub extracted_rgb_sha256: String,
    pub canonical_rgb_sha256: String,
    pub exact_match: bool,
}

/// Extract the active 256x240 native RGB payload from a rendered canvas, failing closed if
/// any integer `scale x scale` block contains non-uniform pixels (blur, bleed, or warp).
pub fn extract_active_native_rgb(
    canvas_rgb: &[u8],
    geom: &DioramaGeometry,
) -> Result<Vec<u8>, String> {
    let expected_len = geom.canvas_w * geom.canvas_h * 3;
    if canvas_rgb.len() != expected_len {
        return Err(format!(
            "canvas RGB length mismatch: got {}, expected {expected_len}",
            canvas_rgb.len()
        ));
    }
    if geom.viewport.x + geom.viewport.width > geom.canvas_w
        || geom.viewport.y + geom.viewport.height > geom.canvas_h
        || geom.viewport.width != NATIVE_W * geom.scale
        || geom.viewport.height != NATIVE_H * geom.scale
    {
        return Err("active viewport geometry is invalid for native 256x240 scale".into());
    }
    let mut native = Vec::with_capacity(NATIVE_W * NATIVE_H * 3);
    for ny in 0..NATIVE_H {
        for nx in 0..NATIVE_W {
            let bx = geom.viewport.x + nx * geom.scale;
            let by = geom.viewport.y + ny * geom.scale;
            let i0 = (by * geom.canvas_w + bx) * 3;
            let ref_px = &canvas_rgb[i0..i0 + 3];
            for sy in 0..geom.scale {
                for sx in 0..geom.scale {
                    let i = ((by + sy) * geom.canvas_w + (bx + sx)) * 3;
                    if &canvas_rgb[i..i + 3] != ref_px {
                        return Err(format!(
                            "active region sub-pixel bleed detected at native ({nx},{ny}) subpixel ({sx},{sy})"
                        ));
                    }
                }
            }
            native.extend_from_slice(ref_px);
        }
    }
    Ok(native)
}

/// Prove that the active 256x240 viewport inside `canvas_rgb` is bit-for-bit identical
/// to `canonical.rgb` (0 differing pixels, exact SHA-256 match).
pub fn verify_active_region_exact(
    canvas_rgb: &[u8],
    geom: &DioramaGeometry,
    canonical: &CanonicalFrame,
    mode_label: &str,
) -> Result<ActiveRegionProof, String> {
    let extracted = extract_active_native_rgb(canvas_rgb, geom)?;
    let mut diff_pixels = 0usize;
    let mut first_diff = None;
    for p in 0..(NATIVE_W * NATIVE_H) {
        let i = p * 3;
        if extracted[i..i + 3] != canonical.rgb[i..i + 3] {
            if first_diff.is_none() {
                first_diff = Some((p % NATIVE_W, p / NATIVE_W));
            }
            diff_pixels += 1;
        }
    }
    let extracted_rgb_sha256 = sha256_hex(&extracted);
    if diff_pixels > 0 || extracted_rgb_sha256 != canonical.rgb_sha256 {
        return Err(format!(
            "active 256x240 region mismatch in {mode_label}: {diff_pixels} differing pixels (first at {:?})",
            first_diff
        ));
    }
    Ok(ActiveRegionProof {
        mode: mode_label.to_string(),
        viewport: geom.viewport,
        scale: geom.scale,
        diff_pixels: 0,
        extracted_rgb_sha256,
        canonical_rgb_sha256: canonical.rgb_sha256.clone(),
        exact_match: true,
    })
}

/// Prove that `PixelExact` mode keeps every pixel outside the active viewport strictly
/// neutral matte with zero surround ornament or parallax leakage.
pub fn verify_pixel_exact_surround(
    canvas_rgb: &[u8],
    geom: &DioramaGeometry,
) -> Result<(), String> {
    let expected_len = geom.canvas_w * geom.canvas_h * 3;
    if canvas_rgb.len() != expected_len {
        return Err("pixel-exact canvas length mismatch".into());
    }
    for y in 0..geom.canvas_h {
        for x in 0..geom.canvas_w {
            if geom.viewport.contains(x, y) {
                continue;
            }
            let i = (y * geom.canvas_w + x) * 3;
            if canvas_rgb[i..i + 3] != PIXEL_EXACT_MATTE {
                return Err(format!(
                    "pixel-exact surround ornament bleed at ({x},{y}): got {:?}, expected {:?}",
                    &canvas_rgb[i..i + 3],
                    PIXEL_EXACT_MATTE
                ));
            }
        }
    }
    Ok(())
}

/// Verify matching size and zero active-viewport jump between two modes/renders.
pub fn verify_matching_geometry(
    diorama_geom: &DioramaGeometry,
    pixel_exact_geom: &DioramaGeometry,
) -> Result<(), String> {
    if diorama_geom != pixel_exact_geom {
        return Err(format!(
            "geometry mismatch on pixel-exact toggle: diorama={diorama_geom:?}, pixel_exact={pixel_exact_geom:?}"
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct SurroundDepthMetrics {
    pub surround_total_pixels: usize,
    pub left_vs_center_diff_pixels: usize,
    pub right_vs_center_diff_pixels: usize,
    pub left_vs_right_diff_pixels: usize,
    pub room_band_diff_pixels: usize,
    pub housing_band_diff_pixels: usize,
    pub bezel_band_diff_pixels: usize,
    pub glass_collar_diff_pixels: usize,
    pub layer_shifts_native_px: LayerShiftTable,
}

#[derive(Clone, Debug, Serialize)]
pub struct LayerShiftTable {
    pub room_x: f32,
    pub housing_x: f32,
    pub bezel_x: f32,
    pub active_frame_x: f32,
    pub glass_collar_x: f32,
}

/// Prove that the surround outside the active 256x240 viewport exhibits real multi-layer
/// parallax across `left`, `center`, and `right` poses while never touching active pixels.
pub fn verify_surround_depth(
    left_rgb: &[u8],
    center_rgb: &[u8],
    right_rgb: &[u8],
    geom: &DioramaGeometry,
) -> Result<SurroundDepthMetrics, String> {
    let expected_len = geom.canvas_w * geom.canvas_h * 3;
    if left_rgb.len() != expected_len
        || center_rgb.len() != expected_len
        || right_rgb.len() != expected_len
    {
        return Err("surround depth verification requires matching canvas sizes".into());
    }

    let cx = geom.viewport.x as f32 + geom.viewport.width as f32 * 0.5;
    let cy = geom.viewport.y as f32 + geom.viewport.height as f32 * 0.5;
    let inv_scale = 1.0 / geom.scale as f32;

    let mut surround_total = 0usize;
    let mut left_vs_center = 0usize;
    let mut right_vs_center = 0usize;
    let mut left_vs_right = 0usize;
    let mut room_band = 0usize;
    let mut housing_band = 0usize;
    let mut bezel_band = 0usize;
    let mut glass_collar = 0usize;

    for y in 0..geom.canvas_h {
        for x in 0..geom.canvas_w {
            if geom.viewport.contains(x, y) {
                continue;
            }
            surround_total += 1;
            let i = (y * geom.canvas_w + x) * 3;
            let l = &left_rgb[i..i + 3];
            let c = &center_rgb[i..i + 3];
            let r = &right_rgb[i..i + 3];
            if l != c {
                left_vs_center += 1;
            }
            if r != c {
                right_vs_center += 1;
            }
            if l != r {
                left_vs_right += 1;
                let nx = (x as f32 + 0.5 - cx) * inv_scale;
                let ny = (y as f32 + 0.5 - cy) * inv_scale;
                let abs_x = nx.abs();
                let abs_y = ny.abs();
                if abs_x <= 137.0 && abs_y <= 129.0 {
                    glass_collar += 1;
                } else if abs_x <= 159.0 && abs_y <= 145.0 {
                    bezel_band += 1;
                } else if abs_x <= 172.0 && abs_y <= 156.0 {
                    housing_band += 1;
                } else {
                    room_band += 1;
                }
            }
        }
    }

    if left_vs_center == 0 || right_vs_center == 0 || left_vs_right == 0 {
        return Err(
            "flat surround rejected: zero parallax pixel difference across left/center/right"
                .into(),
        );
    }
    if room_band == 0 || housing_band == 0 || bezel_band == 0 || glass_collar == 0 {
        return Err(format!(
            "incomplete depth layering: room={room_band}, housing={housing_band}, bezel={bezel_band}, glass_collar={glass_collar}"
        ));
    }

    Ok(SurroundDepthMetrics {
        surround_total_pixels: surround_total,
        left_vs_center_diff_pixels: left_vs_center,
        right_vs_center_diff_pixels: right_vs_center,
        left_vs_right_diff_pixels: left_vs_right,
        room_band_diff_pixels: room_band,
        housing_band_diff_pixels: housing_band,
        bezel_band_diff_pixels: bezel_band,
        glass_collar_diff_pixels: glass_collar,
        layer_shifts_native_px: LayerShiftTable {
            room_x: ROOM_SHIFT_X,
            housing_x: HOUSING_SHIFT_X,
            bezel_x: BEZEL_SHIFT_X,
            active_frame_x: 0.0,
            glass_collar_x: GLASS_SHIFT_X,
        },
    })
}

#[derive(Clone, Debug, Serialize)]
pub struct ReadabilityMetrics {
    pub active_luma_delta: f64,
    pub collar_mean_luma: f64,
    pub max_collar_luma: f64,
    pub collar_subdued: bool,
}

/// Confirm the surround collar stays visually subdued and does not degrade readability.
pub fn verify_readability(
    diorama_center: &[u8],
    geom: &DioramaGeometry,
    canonical: &CanonicalFrame,
) -> Result<ReadabilityMetrics, String> {
    verify_active_region_exact(diorama_center, geom, canonical, "readability_check")?;
    let margin = 10 * geom.scale;
    let x0 = geom.viewport.x.saturating_sub(margin);
    let y0 = geom.viewport.y.saturating_sub(margin);
    let x1 = (geom.viewport.x + geom.viewport.width + margin).min(geom.canvas_w);
    let y1 = (geom.viewport.y + geom.viewport.height + margin).min(geom.canvas_h);

    let mut sum_luma = 0.0f64;
    let mut count = 0u64;
    for y in y0..y1 {
        for x in x0..x1 {
            if geom.viewport.contains(x, y) {
                continue;
            }
            let i = (y * geom.canvas_w + x) * 3;
            sum_luma += f64::from(rgb_luma([
                diorama_center[i],
                diorama_center[i + 1],
                diorama_center[i + 2],
            ]));
            count += 1;
        }
    }
    let collar_mean_luma = sum_luma / count.max(1) as f64;
    if collar_mean_luma > f64::from(MAX_COLLAR_LUMA) {
        return Err(format!(
            "diorama collar too bright ({collar_mean_luma:.2} > {MAX_COLLAR_LUMA:.2}), hurting active frame readability"
        ));
    }
    Ok(ReadabilityMetrics {
        active_luma_delta: 0.0,
        collar_mean_luma: (collar_mean_luma * 100.0).round() / 100.0,
        max_collar_luma: f64::from(MAX_COLLAR_LUMA),
        collar_subdued: true,
    })
}

/// Build a matching-size horizontal comparison strip:
/// `[ Diorama Left | Diorama Center | Diorama Right | Pixel-Exact ]`.
pub fn compose_comparison_strip(
    panels: &[&[u8]],
    geom: &DioramaGeometry,
) -> Result<(usize, usize, Vec<u8>), String> {
    if panels.is_empty() {
        return Err("comparison strip requires at least one panel".into());
    }
    let expected_len = geom.canvas_w * geom.canvas_h * 3;
    for (idx, p) in panels.iter().enumerate() {
        if p.len() != expected_len {
            return Err(format!("panel {idx} has unexpected RGB length"));
        }
    }
    let gap = 4usize;
    let strip_w = panels.len() * geom.canvas_w + (panels.len() - 1) * gap;
    let strip_h = geom.canvas_h;
    let sep = [28u8, 32u8, 40u8];
    let mut rgb = vec![0u8; strip_w * strip_h * 3];
    for px in rgb.as_chunks_mut::<3>().0 {
        *px = sep;
    }
    let row_bytes = geom.canvas_w * 3;
    for (idx, panel) in panels.iter().enumerate() {
        let x_off = idx * (geom.canvas_w + gap);
        for y in 0..strip_h {
            let src = y * row_bytes;
            let dst = (y * strip_w + x_off) * 3;
            rgb[dst..dst + row_bytes].copy_from_slice(&panel[src..src + row_bytes]);
        }
    }
    Ok((strip_w, strip_h, rgb))
}

// ---------------------------------------------------------------------------
// Bounded Keyboard & Pointer Input Controller + Interactive JSONL Session
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DioramaController {
    pub pose: ViewPose,
    pub mode: ViewMode,
    pub step: f32,
}

impl Default for DioramaController {
    fn default() -> Self {
        Self {
            pose: ViewPose::CENTER,
            mode: ViewMode::Diorama,
            step: 0.25,
        }
    }
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputAction {
    Key {
        key: String,
    },
    Pointer {
        x: f64,
        y: f64,
        width: u32,
        height: u32,
    },
    SetPose {
        yaw: f64,
        pitch: f64,
    },
    TogglePixelExact {},
    SetMode {
        mode: String,
    },
    Snapshot {
        include_png_hex: Option<bool>,
    },
    Leave {},
}

impl DioramaController {
    pub fn apply(&mut self, action: &InputAction) -> Result<bool, String> {
        match action {
            InputAction::Key { key } => match key.to_ascii_lowercase().as_str() {
                "left" | "arrowleft" | "a" => {
                    self.pose = ViewPose::clamped(self.pose.yaw - self.step, self.pose.pitch)?;
                }
                "right" | "arrowright" | "d" => {
                    self.pose = ViewPose::clamped(self.pose.yaw + self.step, self.pose.pitch)?;
                }
                "up" | "arrowup" | "w" => {
                    self.pose = ViewPose::clamped(self.pose.yaw, self.pose.pitch - self.step)?;
                }
                "down" | "arrowdown" | "s" => {
                    self.pose = ViewPose::clamped(self.pose.yaw, self.pose.pitch + self.step)?;
                }
                "home" | "center" | "r" => {
                    self.pose = ViewPose::CENTER;
                }
                "p" | "toggle_pixel_exact" => {
                    self.toggle_pixel_exact();
                }
                other => return Err(format!("unsupported diorama key '{other}'")),
            },
            InputAction::Pointer {
                x,
                y,
                width,
                height,
            } => {
                if !x.is_finite() || !y.is_finite() || *width == 0 || *height == 0 {
                    return Err(
                        "pointer input requires finite x/y and non-zero width/height".into(),
                    );
                }
                let nx = (*x / f64::from(*width)) * 2.0 - 1.0;
                let ny = (*y / f64::from(*height)) * 2.0 - 1.0;
                self.pose = ViewPose::clamped(nx as f32, ny as f32)?;
            }
            InputAction::SetPose { yaw, pitch } => {
                if !yaw.is_finite() || !pitch.is_finite() {
                    return Err("set_pose requires finite yaw and pitch".into());
                }
                self.pose = ViewPose::validated(*yaw as f32, *pitch as f32)?;
            }
            InputAction::TogglePixelExact {} => {
                self.toggle_pixel_exact();
            }
            InputAction::SetMode { mode } => match mode.as_str() {
                "diorama" => self.mode = ViewMode::Diorama,
                "pixel_exact" | "pixel-exact" => self.mode = ViewMode::PixelExact,
                other => return Err(format!("unknown view mode '{other}'")),
            },
            InputAction::Snapshot { .. } => {}
            InputAction::Leave {} => return Ok(true),
        }
        Ok(false)
    }

    pub fn toggle_pixel_exact(&mut self) {
        self.mode = match self.mode {
            ViewMode::Diorama => ViewMode::PixelExact,
            ViewMode::PixelExact => ViewMode::Diorama,
        };
    }
}

fn serve_session(
    canonical: &CanonicalFrame,
    geom: &DioramaGeometry,
    mut input: impl BufRead,
    mut output: impl Write,
) -> Result<(), String> {
    let mut ctrl = DioramaController::default();
    let send = |out: &mut dyn Write, v: &Value| -> Result<(), String> {
        writeln!(out, "{v}")
            .and_then(|_| out.flush())
            .map_err(|e| e.to_string())
    };
    send(
        &mut output,
        &json!({
            "v": 1,
            "classification": CLASSIFICATION,
            "on_hardware_proof": false,
            "on_cartridge_proof": false,
            "scene": canonical.scene,
            "source_file": canonical.source_file,
            "canonical_png_sha256": canonical.png_sha256,
            "canonical_rgb_sha256": canonical.rgb_sha256,
            "geometry": geom,
            "mode": ctrl.mode.as_str(),
            "pose": ctrl.pose,
        }),
    )?;

    loop {
        let mut line = Vec::new();
        let n = (&mut input)
            .take(1025)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        if n > 1024 {
            if !line.ends_with(b"\n") {
                input.skip_until(b'\n').map_err(|e| e.to_string())?;
            }
            send(
                &mut output,
                &json!({"v": 1, "error": "session input exceeds 1024 bytes", "mode": ctrl.mode.as_str(), "pose": ctrl.pose}),
            )?;
            continue;
        }
        let action = match serde_json::from_slice::<InputAction>(&line) {
            Ok(a) => a,
            Err(_) => {
                send(
                    &mut output,
                    &json!({"v": 1, "error": "invalid diorama session command", "mode": ctrl.mode.as_str(), "pose": ctrl.pose}),
                )?;
                continue;
            }
        };
        let include_png_hex = matches!(
            action,
            InputAction::Snapshot {
                include_png_hex: Some(true)
            }
        );
        match ctrl.apply(&action) {
            Ok(leave) => {
                let rgb = render_frame(canonical, geom, ctrl.mode, ctrl.pose)?;
                let png = png_encode(geom.canvas_w, geom.canvas_h, &rgb)?;
                let mut reply = json!({
                    "v": 1,
                    "classification": CLASSIFICATION,
                    "mode": ctrl.mode.as_str(),
                    "pose": ctrl.pose,
                    "viewport": geom.viewport,
                    "active_region_exact": true,
                    "canonical_rgb_sha256": canonical.rgb_sha256,
                    "frame_sha256": sha256_hex(&png),
                });
                if include_png_hex {
                    use std::fmt::Write as _;
                    let mut hex = String::with_capacity(png.len() * 2);
                    for b in png {
                        let _ = write!(hex, "{b:02x}");
                    }
                    reply["png_hex"] = hex.into();
                }
                send(&mut output, &reply)?;
                if leave {
                    return Ok(());
                }
            }
            Err(err) => {
                send(
                    &mut output,
                    &json!({"v": 1, "error": err, "mode": ctrl.mode.as_str(), "pose": ctrl.pose}),
                )?;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Verification Suite & 6 Planted Fail-Closed Negative Controls
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize)]
pub struct NegativeControlResult {
    pub id: &'static str,
    pub passed: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DioramaCheckReport {
    pub classification: &'static str,
    pub on_hardware_proof: bool,
    pub on_cartridge_proof: bool,
    pub scene: String,
    pub source_file: String,
    pub rom: Option<String>,
    pub rom_sha256: Option<String>,
    pub frame_number: Option<u64>,
    pub canonical_png_sha256: String,
    pub canonical_rgb_sha256: String,
    pub geometry: DioramaGeometry,
    pub active_proofs: Vec<ActiveRegionProof>,
    pub surround_depth: SurroundDepthMetrics,
    pub readability: ReadabilityMetrics,
    pub negative_controls: Vec<NegativeControlResult>,
    pub passed: bool,
}

pub fn run_check_report(
    canonical: &CanonicalFrame,
    scale: usize,
) -> Result<DioramaCheckReport, String> {
    let geom = DioramaGeometry::new(scale)?;

    let left_rgb = render_frame(canonical, &geom, ViewMode::Diorama, ViewPose::LEFT)?;
    let center_rgb = render_frame(canonical, &geom, ViewMode::Diorama, ViewPose::CENTER)?;
    let right_rgb = render_frame(canonical, &geom, ViewMode::Diorama, ViewPose::RIGHT)?;
    let exact_rgb = render_frame(canonical, &geom, ViewMode::PixelExact, ViewPose::CENTER)?;

    // Also prove PixelExact ignores parallax shift and remains byte-identical across poses.
    let exact_left = render_frame(canonical, &geom, ViewMode::PixelExact, ViewPose::LEFT)?;
    if exact_left != exact_rgb {
        return Err("pixel-exact view changed when parallax yaw moved".into());
    }

    verify_matching_geometry(&geom, &geom)?;
    let active_proofs = vec![
        verify_active_region_exact(&left_rgb, &geom, canonical, "diorama_left")?,
        verify_active_region_exact(&center_rgb, &geom, canonical, "diorama_center")?,
        verify_active_region_exact(&right_rgb, &geom, canonical, "diorama_right")?,
        verify_active_region_exact(&exact_rgb, &geom, canonical, "pixel_exact")?,
    ];
    verify_pixel_exact_surround(&exact_rgb, &geom)?;
    let surround_depth = verify_surround_depth(&left_rgb, &center_rgb, &right_rgb, &geom)?;
    let readability = verify_readability(&center_rgb, &geom, canonical)?;

    // Verify bounded keyboard/pointer input controller and pixel-exact view toggle.
    let mut ctrl = DioramaController::default();
    for _ in 0..8 {
        ctrl.apply(&InputAction::Key {
            key: "right".into(),
        })?;
    }
    if ctrl.pose.yaw != 1.0 {
        return Err(format!("keyboard clamp failed: yaw={}", ctrl.pose.yaw));
    }
    ctrl.apply(&InputAction::Pointer {
        x: -500.0,
        y: 900.0,
        width: 768,
        height: 672,
    })?;
    if ctrl.pose.yaw != -1.0 || ctrl.pose.pitch != 1.0 {
        return Err(format!("pointer clamp failed: {:?}", ctrl.pose));
    }
    ctrl.apply(&InputAction::TogglePixelExact {})?;
    if ctrl.mode != ViewMode::PixelExact {
        return Err("pixel-exact toggle failed to switch to PixelExact".into());
    }
    ctrl.apply(&InputAction::Key { key: "p".into() })?;
    if ctrl.mode != ViewMode::Diorama {
        return Err("key 'p' failed to toggle back to Diorama".into());
    }

    // 6 Planted fail-closed negative controls.
    let mut negative_controls = Vec::new();

    // NC1: Source frame tampering (1-bit PNG flip + 1-pixel re-encoded frame tampering).
    let mut bad_png = canonical.png_bytes.clone();
    let mid = bad_png.len() / 2;
    bad_png[mid] ^= 0x01;
    let meta = CanonicalSourceMeta {
        scene: canonical.scene.clone(),
        source_file: canonical.source_file.clone(),
        title: canonical.title.clone(),
        rom: canonical.rom.clone(),
        rom_sha256: canonical.rom_sha256.clone(),
        frame_number: canonical.frame_number,
    };
    let nc1_raw = verify_canonical_png_bytes(meta.clone(), bad_png, &canonical.png_sha256);
    let mut altered_rgb = canonical.rgb.clone();
    altered_rgb[3 * (120 * NATIVE_W + 128)] ^= 0x01;
    let reencoded_bad = png_encode(NATIVE_W, NATIVE_H, &altered_rgb)?;
    let nc1_reenc = verify_canonical_png_bytes(meta, reencoded_bad, &canonical.png_sha256);
    if nc1_raw.is_ok() || nc1_reenc.is_ok() {
        return Err("NC1 failed: tampered source frame was not rejected".into());
    }
    negative_controls.push(NegativeControlResult {
        id: "NC1_tampered_source_frame",
        passed: true,
        detail: "1-bit PNG corruption and 1-pixel re-encoded frame both rejected on SHA-256".into(),
    });

    // NC2: Active-region bleed in Pixel-Exact mode (both sub-pixel and whole-native-pixel).
    let mut bleed_exact_sub = exact_rgb.clone();
    let bleed_idx = ((geom.viewport.y + 4 * geom.scale) * geom.canvas_w
        + (geom.viewport.x + 8 * geom.scale))
        * 3;
    bleed_exact_sub[bleed_idx] ^= 0x01;
    let nc2_sub = verify_active_region_exact(&bleed_exact_sub, &geom, canonical, "nc2_subpixel");

    let mut bleed_exact_whole = exact_rgb.clone();
    for sy in 0..geom.scale {
        for sx in 0..geom.scale {
            let idx = ((geom.viewport.y + 4 * geom.scale + sy) * geom.canvas_w
                + (geom.viewport.x + 8 * geom.scale + sx))
                * 3;
            bleed_exact_whole[idx] ^= 0x01;
        }
    }
    let nc2_whole =
        verify_active_region_exact(&bleed_exact_whole, &geom, canonical, "nc2_whole_pixel");
    if nc2_sub.is_ok() || nc2_whole.is_ok() {
        return Err("NC2 failed: active-region bleed in pixel-exact mode was not caught".into());
    }
    negative_controls.push(NegativeControlResult {
        id: "NC2_active_region_bleed_pixel_exact",
        passed: true,
        detail: format!(
            "sub-pixel ({}) and whole-pixel ({})",
            nc2_sub.unwrap_err(),
            nc2_whole.unwrap_err()
        ),
    });

    // NC3: Active-region bleed in Diorama mode (e.g., simulated glass reflection inside 256x240).
    let mut bleed_diorama = left_rgb.clone();
    let active_center_idx = ((geom.viewport.y + 120 * geom.scale) * geom.canvas_w
        + (geom.viewport.x + 128 * geom.scale))
        * 3
        + 2;
    bleed_diorama[active_center_idx] = bleed_diorama[active_center_idx].wrapping_add(1);
    let nc3 = verify_active_region_exact(&bleed_diorama, &geom, canonical, "nc3_diorama_left");
    if nc3.is_ok() {
        return Err("NC3 failed: active-region bleed in diorama mode was not caught".into());
    }
    negative_controls.push(NegativeControlResult {
        id: "NC3_active_region_bleed_diorama",
        passed: true,
        detail: nc3.unwrap_err(),
    });

    // NC4: Flat surround with zero parallax depth.
    let nc4 = verify_surround_depth(&center_rgb, &center_rgb, &center_rgb, &geom);
    if nc4.is_ok() {
        return Err("NC4 failed: flat surround with zero parallax was not rejected".into());
    }
    negative_controls.push(NegativeControlResult {
        id: "NC4_flat_surround_no_parallax",
        passed: true,
        detail: nc4.unwrap_err(),
    });

    // NC5: Active viewport shift on pixel-exact toggle.
    let mut shifted = geom;
    shifted.viewport.x += 1;
    let nc5 = verify_matching_geometry(&geom, &shifted);
    if nc5.is_ok() {
        return Err("NC5 failed: viewport shift on pixel-exact toggle was not rejected".into());
    }
    negative_controls.push(NegativeControlResult {
        id: "NC5_viewport_shift_on_toggle",
        passed: true,
        detail: nc5.unwrap_err(),
    });

    // NC6: Unbounded / non-finite / malformed input rejection.
    let saved_pose = ctrl.pose;
    let bad_inputs = [
        InputAction::SetPose {
            yaw: f64::NAN,
            pitch: 0.0,
        },
        InputAction::SetPose {
            yaw: 1.5,
            pitch: 0.0,
        },
        InputAction::Pointer {
            x: f64::INFINITY,
            y: 0.0,
            width: 768,
            height: 672,
        },
        InputAction::Pointer {
            x: 10.0,
            y: 10.0,
            width: 0,
            height: 672,
        },
        InputAction::Key {
            key: "webcam_enable".into(),
        },
    ];
    for bad in &bad_inputs {
        if ctrl.apply(bad).is_ok() {
            return Err("NC6 failed: invalid/unbounded controller input was accepted".into());
        }
    }
    if ctrl.pose != saved_pose {
        return Err("NC6 failed: rejected input mutated prior valid pose state".into());
    }
    negative_controls.push(NegativeControlResult {
        id: "NC6_unbounded_input_rejection",
        passed: true,
        detail: "NaN, out-of-range pose, non-finite/zero-canvas pointer, and unsupported key rejected without mutating state".into(),
    });

    Ok(DioramaCheckReport {
        classification: CLASSIFICATION,
        on_hardware_proof: false,
        on_cartridge_proof: false,
        scene: canonical.scene.clone(),
        source_file: canonical.source_file.clone(),
        rom: canonical.rom.clone(),
        rom_sha256: canonical.rom_sha256.clone(),
        frame_number: canonical.frame_number,
        canonical_png_sha256: canonical.png_sha256.clone(),
        canonical_rgb_sha256: canonical.rgb_sha256.clone(),
        geometry: geom,
        active_proofs,
        surround_depth,
        readability,
        negative_controls,
        passed: true,
    })
}

/// Render fixed `left`, `center`, `right`, `pixel-exact`, `comparison-strip`, and verified
/// `canonical-native.png` plus `manifest.json` into `out_dir`.
pub fn render_showcase_bundle(
    canonical: &CanonicalFrame,
    scale: usize,
    out_dir: &Path,
) -> Result<Value, String> {
    let report = run_check_report(canonical, scale)?;
    let geom = report.geometry;
    fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;

    let left_rgb = render_frame(canonical, &geom, ViewMode::Diorama, ViewPose::LEFT)?;
    let center_rgb = render_frame(canonical, &geom, ViewMode::Diorama, ViewPose::CENTER)?;
    let right_rgb = render_frame(canonical, &geom, ViewMode::Diorama, ViewPose::RIGHT)?;
    let exact_rgb = render_frame(canonical, &geom, ViewMode::PixelExact, ViewPose::CENTER)?;
    let (strip_w, strip_h, strip_rgb) =
        compose_comparison_strip(&[&left_rgb, &center_rgb, &right_rgb, &exact_rgb], &geom)?;

    let left_png = png_encode(geom.canvas_w, geom.canvas_h, &left_rgb)?;
    let center_png = png_encode(geom.canvas_w, geom.canvas_h, &center_rgb)?;
    let right_png = png_encode(geom.canvas_w, geom.canvas_h, &right_rgb)?;
    let exact_png = png_encode(geom.canvas_w, geom.canvas_h, &exact_rgb)?;
    let strip_png = png_encode(strip_w, strip_h, &strip_rgb)?;

    let write_file = |name: &str, bytes: &[u8]| -> Result<String, String> {
        let p = out_dir.join(name);
        fs::write(&p, bytes).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(sha256_hex(bytes))
    };

    let canonical_sha = write_file("canonical-native.png", &canonical.png_bytes)?;
    let left_sha = write_file("diorama-left.png", &left_png)?;
    let center_sha = write_file("diorama-center.png", &center_png)?;
    let right_sha = write_file("diorama-right.png", &right_png)?;
    let exact_sha = write_file("pixel-exact.png", &exact_png)?;
    let strip_sha = write_file("comparison-strip.png", &strip_png)?;

    let manifest = json!({
        "schema": 1,
        "issue": 143,
        "classification": CLASSIFICATION,
        "on_hardware_proof": false,
        "on_cartridge_proof": false,
        "canonical_source": {
            "scene": canonical.scene,
            "file": canonical.source_file,
            "title": canonical.title,
            "rom": canonical.rom,
            "rom_sha256": canonical.rom_sha256,
            "frame": canonical.frame_number,
            "width": NATIVE_W,
            "height": NATIVE_H,
            "png_sha256": canonical_sha,
            "rgb_sha256": canonical.rgb_sha256,
        },
        "geometry": geom,
        "outputs": {
            "canonical_native": {"file": "canonical-native.png", "width": NATIVE_W, "height": NATIVE_H, "png_sha256": canonical_sha},
            "diorama_left": {"file": "diorama-left.png", "width": geom.canvas_w, "height": geom.canvas_h, "yaw": -1.0, "pitch": 0.0, "png_sha256": left_sha},
            "diorama_center": {"file": "diorama-center.png", "width": geom.canvas_w, "height": geom.canvas_h, "yaw": 0.0, "pitch": 0.0, "png_sha256": center_sha},
            "diorama_right": {"file": "diorama-right.png", "width": geom.canvas_w, "height": geom.canvas_h, "yaw": 1.0, "pitch": 0.0, "png_sha256": right_sha},
            "pixel_exact": {"file": "pixel-exact.png", "width": geom.canvas_w, "height": geom.canvas_h, "png_sha256": exact_sha},
            "comparison_strip": {"file": "comparison-strip.png", "width": strip_w, "height": strip_h, "panels": ["diorama_left", "diorama_center", "diorama_right", "pixel_exact"], "png_sha256": strip_sha},
        },
        "verification": report,
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    fs::write(out_dir.join("manifest.json"), text)
        .map_err(|e| format!("{}: {e}", out_dir.join("manifest.json").display()))?;
    Ok(manifest)
}

// ---------------------------------------------------------------------------
// CLI Entry Point (`cargo t4n crt-diorama ...`)
// ---------------------------------------------------------------------------

fn usage() -> &'static str {
    "usage:
  tokens4nes-cli crt-diorama check [--scene <name>] [--input <png> --expected-sha256 <hex>] [--scale <1..4>] [--json]
  tokens4nes-cli crt-diorama render [--scene <name>] [--input <png> --expected-sha256 <hex>] [--scale <1..4>] [--out-dir <dir>] [--json]
  tokens4nes-cli crt-diorama session [--scene <name>] [--input <png> --expected-sha256 <hex>] [--scale <1..4>]"
}

pub fn cmd(root: &Path, args: &[String]) -> Result<(), String> {
    let sub = args.first().map(String::as_str).unwrap_or("check");
    if matches!(sub, "-h" | "--help" | "help") {
        println!("{}", usage());
        return Ok(());
    }
    let rest = if matches!(sub, "check" | "render" | "session") {
        &args[1..]
    } else {
        return Err(format!(
            "unknown crt-diorama subcommand '{sub}'\n{}",
            usage()
        ));
    };

    let mut scene = DEFAULT_SCENE.to_string();
    let mut input_path: Option<PathBuf> = None;
    let mut expected_sha: Option<String> = None;
    let mut scale = DEFAULT_SCALE;
    let mut out_dir = root.join("build/crt-diorama");
    let mut json_out = false;

    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--scene" if i + 1 < rest.len() => {
                scene = rest[i + 1].clone();
                i += 1;
            }
            "--input" if i + 1 < rest.len() => {
                input_path = Some(PathBuf::from(&rest[i + 1]));
                i += 1;
            }
            "--expected-sha256" if i + 1 < rest.len() => {
                expected_sha = Some(rest[i + 1].clone());
                i += 1;
            }
            "--scale" if i + 1 < rest.len() => {
                scale = rest[i + 1]
                    .parse()
                    .map_err(|_| "invalid --scale (expected integer 1..=4)".to_string())?;
                i += 1;
            }
            "--out-dir" if i + 1 < rest.len() => {
                out_dir = PathBuf::from(&rest[i + 1]);
                i += 1;
            }
            "--json" => json_out = true,
            "-h" | "--help" => {
                println!("{}", usage());
                return Ok(());
            }
            other => {
                return Err(format!("unknown crt-diorama flag '{other}'\n{}", usage()));
            }
        }
        i += 1;
    }

    let canonical = match (input_path, expected_sha) {
        (Some(path), Some(sha)) => load_canonical_from_file(&path, &sha)?,
        (Some(_), None) => {
            return Err("--input requires --expected-sha256 <64-hex> (fail closed)".into());
        }
        (None, Some(_)) => {
            return Err("--expected-sha256 requires --input <png>".into());
        }
        (None, None) => load_canonical_from_manifest(root, &scene)?,
    };

    match sub {
        "check" => {
            let report = run_check_report(&canonical, scale)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "CRT Diorama ({}, #143): PASS on '{}' ({}x{} -> {}x{} @ {}x)",
                    report.classification,
                    report.scene,
                    NATIVE_W,
                    NATIVE_H,
                    report.geometry.canvas_w,
                    report.geometry.canvas_h,
                    report.geometry.scale
                );
                println!(
                    "  canonical PNG SHA-256: {} | RGB24 SHA-256: {}",
                    &report.canonical_png_sha256[..16],
                    &report.canonical_rgb_sha256[..16]
                );
                println!(
                    "  active 256x240 diff pixels: 0 across left/center/right/pixel-exact | collar mean luma: {:.2}/{:.0}",
                    report.readability.collar_mean_luma, report.readability.max_collar_luma
                );
                println!(
                    "  surround parallax diff (L vs R): {} px (room={}, housing={}, bezel={}, glass_collar={})",
                    report.surround_depth.left_vs_right_diff_pixels,
                    report.surround_depth.room_band_diff_pixels,
                    report.surround_depth.housing_band_diff_pixels,
                    report.surround_depth.bezel_band_diff_pixels,
                    report.surround_depth.glass_collar_diff_pixels,
                );
                println!(
                    "  planted negative controls: {}/{} caught fail-closed (not on-hardware or on-cartridge proof)",
                    report.negative_controls.len(),
                    report.negative_controls.len()
                );
            }
            Ok(())
        }
        "render" => {
            let manifest = render_showcase_bundle(&canonical, scale, &out_dir)?;
            if json_out {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
                );
            } else {
                println!(
                    "CRT Diorama ({}, #143): wrote deterministic left/center/right/pixel-exact/comparison-strip and manifest.json to {}",
                    CLASSIFICATION,
                    out_dir.display()
                );
                println!(
                    "  canonical source: {} (PNG {}, RGB24 {})",
                    canonical.source_file,
                    &canonical.png_sha256[..16],
                    &canonical.rgb_sha256[..16]
                );
            }
            Ok(())
        }
        "session" => {
            let geom = DioramaGeometry::new(scale)?;
            serve_session(&canonical, &geom, io::stdin().lock(), io::stdout().lock())
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn canonical_midnight_signal_diorama_check_and_negative_controls_pass() {
        let canonical = load_canonical_from_manifest(&repo_root(), DEFAULT_SCENE)
            .expect("midnight-signal canonical capture should verify");
        assert_eq!(
            canonical.png_sha256,
            "531b300b81030d2096db36720b81a624b82f6de37c370c92b36c94ab055da86b"
        );
        let report = run_check_report(&canonical, 2).expect("diorama check should pass");
        assert!(report.passed);
        assert_eq!(report.classification, "host showcase");
        assert!(!report.on_hardware_proof);
        assert!(!report.on_cartridge_proof);
        assert_eq!(report.active_proofs.len(), 4);
        assert!(
            report
                .active_proofs
                .iter()
                .all(|p| p.exact_match && p.diff_pixels == 0)
        );
        assert!(report.surround_depth.left_vs_right_diff_pixels > 0);
        assert!(report.readability.collar_subdued);
        assert_eq!(report.negative_controls.len(), 6);
        assert!(report.negative_controls.iter().all(|nc| nc.passed));
    }

    #[test]
    fn deterministic_renders_and_bundle_outputs_are_reproducible() {
        let canonical = load_canonical_from_manifest(&repo_root(), DEFAULT_SCENE).unwrap();
        let dir = std::env::temp_dir().join(format!("t4n-crt-diorama-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let m1 = render_showcase_bundle(&canonical, 1, &dir).unwrap();
        let m2 = render_showcase_bundle(&canonical, 1, &dir).unwrap();
        assert_eq!(m1["outputs"], m2["outputs"]);
        assert_ne!(
            m1["outputs"]["diorama_left"]["png_sha256"],
            m1["outputs"]["diorama_right"]["png_sha256"]
        );
        assert_ne!(
            m1["outputs"]["diorama_center"]["png_sha256"],
            m1["outputs"]["pixel_exact"]["png_sha256"]
        );
        // Verify comparison strip decodes cleanly with expected dimensions.
        let strip_bytes = fs::read(dir.join("comparison-strip.png")).unwrap();
        let (sw, sh, _) = png_decode(&strip_bytes).unwrap();
        let geom = DioramaGeometry::new(1).unwrap();
        assert_eq!((sw, sh), (geom.canvas_w * 4 + 12, geom.canvas_h));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn interactive_session_handles_keyboard_pointer_toggle_and_rejects_bad_input() {
        let canonical = load_canonical_from_manifest(&repo_root(), DEFAULT_SCENE).unwrap();
        let geom = DioramaGeometry::new(1).unwrap();
        let requests = concat!(
            "{\"op\":\"key\",\"key\":\"left\"}\n",
            "{\"op\":\"pointer\",\"x\":384,\"y\":168,\"width\":384,\"height\":336}\n",
            "{\"op\":\"toggle_pixel_exact\"}\n",
            "{\"op\":\"set_pose\",\"yaw\":9.0,\"pitch\":0.0}\n",
            "{\"op\":\"unknown_op\"}\n",
            "{\"op\":\"leave\"}\n"
        );
        let mut out = Vec::new();
        serve_session(&canonical, &geom, requests.as_bytes(), &mut out).unwrap();
        let lines: Vec<Value> = out
            .split(|&b| b == b'\n')
            .filter(|l| !l.is_empty())
            .map(|l| serde_json::from_slice(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 7);
        assert_eq!(lines[0]["classification"], "host showcase");
        assert_eq!(lines[0]["on_hardware_proof"], false);
        assert_eq!(lines[1]["pose"]["yaw"], -0.25);
        assert_eq!(lines[1]["active_region_exact"], true);
        assert_eq!(lines[2]["pose"]["yaw"], 1.0);
        assert_eq!(lines[3]["mode"], "pixel_exact");
        assert_eq!(lines[3]["active_region_exact"], true);
        assert!(
            lines[4]["error"]
                .as_str()
                .unwrap()
                .contains("out of bounds")
        );
        assert!(lines[5]["error"].as_str().unwrap().contains("invalid"));
        assert_eq!(lines[6]["mode"], "pixel_exact");
    }

    #[test]
    fn rejects_unverified_or_non_native_dimensions() {
        let fake_rgb = vec![0u8; 64 * 64 * 3];
        let fake_png = png_encode(64, 64, &fake_rgb).unwrap();
        let sha = sha256_hex(&fake_png);
        let err = verify_canonical_png_bytes(
            CanonicalSourceMeta {
                scene: "small".into(),
                source_file: "small.png".into(),
                title: "small".into(),
                rom: None,
                rom_sha256: None,
                frame_number: None,
            },
            fake_png,
            &sha,
        )
        .unwrap_err();
        assert!(err.contains("256x240"), "unexpected error: {err}");
    }
}
