//! `apu-reference`: record a MesenCE audio reference for `apu-compare` (Linux only).
//!
//! MesenCE runs headless in `--testrunner` mode on the one generic driver with no
//! input. `tools/mesen-wav-shim` is preloaded with `LD_PRELOAD`; it starts MesenCE's
//! own WAV recorder once the core reports a running game. This verb waits for the
//! recorder before the first frame, runs N frames, stops the recorder and then the
//! emulator, and checks the WAV header before publishing it.

use crate::mesen_link::{Emu, Link};
use crate::nes2::sha256_hex;
use crate::run_directory::RunDirectory;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const USAGE: &str =
    "apu-reference <rom.nes> --frames N --out <ref.wav> --mesen <path> [--shim <libmesen_wav_shim.so>]";

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut rom, mut frames, mut out, mut mesen, mut shim) = (None, None, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| format!("{a} needs a value\nusage: {USAGE}"));
        match a.as_str() {
            "--frames" => frames = Some(value()?.parse::<u32>().map_err(|_| "--frames needs a number")?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--mesen" => mesen = Some(PathBuf::from(value()?)),
            "--shim" => shim = Some(PathBuf::from(value()?)),
            flag if flag.starts_with("--") => return Err(format!("unknown flag {flag}\nusage: {USAGE}")),
            _ if rom.is_none() => rom = Some(PathBuf::from(a)),
            _ => return Err(format!("usage: {USAGE}")),
        }
    }
    let (Some(rom), Some(frames), Some(out), Some(mesen)) = (rom, frames, out, mesen) else {
        return Err(format!("usage: {USAGE}"));
    };
    if frames == 0 {
        return Err("--frames must be at least 1".into());
    }
    if !cfg!(target_os = "linux") {
        return Err("apu-reference needs Linux: it preloads a library into MesenCE with LD_PRELOAD".into());
    }
    let shim = match shim {
        Some(s) => s,
        None => build_shim()?,
    };
    let shim = shim.canonicalize().map_err(|e| format!("{}: {e}", shim.display()))?;
    record(&rom, frames, &out, &mesen, &shim)
}

/// Build `tools/mesen-wav-shim` into `build/mesen-wav-shim` and return the library.
fn build_shim() -> Result<PathBuf, String> {
    let root = std::env::current_dir().map_err(|e| e.to_string())?;
    let manifest = root.join("tools/mesen-wav-shim/Cargo.toml");
    if !manifest.is_file() {
        return Err("run from the repository root, or pass --shim <libmesen_wav_shim.so>".into());
    }
    let target = root.join("build/mesen-wav-shim");
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--release", "--quiet", "--manifest-path"])
        .arg(&manifest)
        .arg("--target-dir")
        .arg(&target)
        .status()
        .map_err(|e| format!("cannot run cargo: {e}"))?;
    if !status.success() {
        return Err(format!("building tools/mesen-wav-shim failed ({status})"));
    }
    Ok(target.join("release/libmesen_wav_shim.so"))
}

fn wait_for(path: &Path, present: bool, limit: Duration, what: &str) -> Result<(), String> {
    let deadline = Instant::now() + limit;
    while path.exists() != present {
        if Instant::now() > deadline {
            return Err(format!("timed out waiting for {what}"));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(())
}

fn record(rom: &Path, frames: u32, out: &Path, mesen: &Path, shim: &Path) -> Result<(), String> {
    let scratch = RunDirectory::create(&std::env::temp_dir())?;
    let cfg = scratch.0.join("profile");
    crate::mesen::prepare_disposable_cfg(&cfg, mesen)?;
    let (staged_rom, rom_sha) = crate::mesen::stage_rom(&cfg, rom)?;
    let wav = scratch.0.join("reference.wav");
    let marker = |ext: &str| scratch.0.join(format!("reference.wav{ext}"));
    // NTSC runs about 60 frames a second; allow a slow host four times that plus start-up.
    let timeout = 120 + frames / 15;
    let mut cmd = crate::mesen::portable_command(&cfg);
    cmd.arg("--testrunner")
        .arg(format!("--timeout={timeout}"))
        .arg(&staged_rom)
        .env("SDL_AUDIODRIVER", "dummy")
        .env("SDL_VIDEODRIVER", "dummy")
        .env("LD_PRELOAD", shim)
        .env("TOKENS4NES_WAV", &wav);
    let mut link = Link::launch(cmd, &cfg, &scratch.0.join("link"))?;
    let result = (|| {
        wait_for(&marker(".rec"), true, Duration::from_secs(60), "the MesenCE WAV recorder to start")?;
        link.advance(frames)?;
        fs::remove_file(marker(".rec")).map_err(|e| e.to_string())?;
        wait_for(&marker(".done"), true, Duration::from_secs(60), "the MesenCE WAV recorder to stop")
    })();
    let code = link.stop(0)?;
    result?;
    if code != 0 {
        return Err(format!("MesenCE exited {code}"));
    }
    let bytes = fs::read(&wav).map_err(|e| format!("MesenCE wrote no WAV: {e}"))?;
    let (rate, channels, data) = wav_shape(&bytes)?;
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(out, &bytes).map_err(|e| format!("{}: {e}", out.display()))?;
    let seconds = data as f64 / (f64::from(rate) * f64::from(channels) * 2.0);
    println!(
        "MesenCE reference: {} ({frames} frames from power-on, ROM SHA-256 {rom_sha}): {rate} Hz, {channels} channels, {seconds:.2} s, SHA-256 {}",
        out.display(),
        sha256_hex(&bytes)
    );
    Ok(())
}

/// Sample rate, channels and data bytes of a 16-bit PCM WAV whose chunk sizes
/// agree with the file length.
fn wav_shape(b: &[u8]) -> Result<(u32, u16, usize), String> {
    let u32_at = |i: usize| b.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    if b.len() < 44 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("MesenCE output is not a RIFF WAVE file".into());
    }
    if u32_at(4) != Some(b.len() as u32 - 8) {
        return Err("WAV RIFF size disagrees with the file length (recorder not finalized)".into());
    }
    let mut at = 12;
    let (mut fmt, mut data) = (None, None);
    while at + 8 <= b.len() {
        let size = u32_at(at + 4).unwrap() as usize;
        match &b[at..at + 4] {
            b"fmt " => fmt = Some(at + 8),
            b"data" => data = Some(size),
            _ => {}
        }
        at += 8 + size + (size & 1);
    }
    if at != b.len() {
        return Err("WAV chunks do not end at the end of the file".into());
    }
    let f = fmt.ok_or("WAV has no fmt chunk")?;
    let format = u16::from_le_bytes([b[f], b[f + 1]]);
    let channels = u16::from_le_bytes([b[f + 2], b[f + 3]]);
    let bits = u16::from_le_bytes([b[f + 14], b[f + 15]]);
    if format != 1 || bits != 16 || channels == 0 {
        return Err(format!("expected 16-bit PCM, found format {format} with {bits} bits"));
    }
    let data = data.ok_or("WAV has no data chunk")?;
    if data == 0 {
        return Err("WAV has no samples".into());
    }
    Ok((u32_at(f + 4).unwrap(), channels, data))
}

#[cfg(test)]
mod tests {
    #[test]
    fn wav_shape_reads_renderer_output_and_rejects_truncation() {
        let pcm = vec![0i16; 4410];
        let bytes = crate::apu::wav_bytes(&pcm, 44100);
        assert_eq!(super::wav_shape(&bytes).unwrap(), (44100, 1, 8820));
        assert!(super::wav_shape(&bytes[..bytes.len() - 2]).is_err());
    }
}
