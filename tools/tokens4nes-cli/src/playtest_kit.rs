//! `tokens4nes-cli playtest-kit <out-dir>`: one command that builds every
//! cartridge for a flash-cart playtest and writes a manifest beside the ROMs.
//!
//! It fetches only the pinned public inputs that `ci` already fetches (the
//! stories260K checkpoint and tokenizer, the Quick, Draw! drawings and CMUdict),
//! each with its size and SHA-256 check. It never downloads a ROM: every image in
//! the kit is assembled here from this repository's sources. Controls and things
//! to try come from `docs/playtest-guide.md`, so the guide stays the one place
//! that describes each cartridge.

use crate::nes2::{sha256_hex, verify_nes2_file};
use crate::run_directory::RunDirectory;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const GUIDE: &str = "docs/playtest-guide.md";
/// Persistent cache for the pinned drawings and dictionary, under `build/`.
const INPUTS: &str = "build/playtest-inputs";
/// Cartridges that need a trained or fetched input beyond the stock checkpoint.
const IMAGE_TARGETS: [&str; 2] = ["imagine", "game-image"];
const VOICE_TARGETS: [&str; 2] = ["voice-booth", "game-speech"];

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Entry {
    pub rom: String,
    pub target: String,
    pub title: String,
    pub sha256: String,
    pub bytes: u64,
    pub mapper: u16,
    pub board: String,
    pub prg_rom_kib: usize,
    pub prg_ram_kib: usize,
    pub chr_rom_kib: usize,
    pub chr_ram_kib: usize,
    pub battery: bool,
    pub summary: String,
    pub controls: String,
    pub try_this: String,
    pub self_check: String,
}

#[derive(Serialize, Deserialize, Debug)]
pub(crate) struct Manifest {
    pub schema: String,
    pub guide: String,
    pub roms: Vec<Entry>,
}

/// One `### Title (`rom`, `_suffix`)` section of the playtest guide.
#[derive(Debug, PartialEq)]
struct Section {
    title: String,
    roms: Vec<String>,
    summary: String,
    controls: String,
    try_this: String,
}

fn usage() -> String {
    "usage: tokens4nes-cli playtest-kit <out-dir> [--force]\n       tokens4nes-cli playtest-kit --verify <original-kit> <copied-kit>\n  fetch the pinned inputs, build every cartridge, run rom-check on each and copy\n  the ROMs with MANIFEST.md, manifest.json and SHA256SUMS into <out-dir>".into()
}

pub fn run(args: &[String]) -> Result<(), String> {
    if let [flag, original, copy] = args && flag == "--verify" {
        return verify_copy(Path::new(original), Path::new(copy));
    }
    let mut out = None;
    let mut force = false;
    for a in args {
        match a.as_str() {
            "--force" => force = true,
            "-h" | "--help" => {
                println!("{}", usage());
                return Ok(());
            }
            flag if flag.starts_with("--") => return Err(format!("unknown playtest-kit flag {flag}\n{}", usage())),
            dir if out.is_none() => out = Some(PathBuf::from(dir)),
            _ => return Err(usage()),
        }
    }
    let out = out.ok_or_else(usage)?;
    let out = std::env::current_dir().map_err(|e| e.to_string())?.join(out);
    crate::ci::enter_repo_root()?;
    build_kit(&out, force).map(|_| ())
}

fn verb(args: &[&str]) -> Result<(), String> {
    println!("-- tokens4nes-cli {}", args.join(" "));
    crate::dispatch(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
}

/// Every cartridge in the kit as (build target, ROM file name), stock set first.
fn kit_targets() -> Result<Vec<(&'static str, &'static str)>, String> {
    crate::ALL_TARGETS
        .iter()
        .chain(&IMAGE_TARGETS)
        .chain(&VOICE_TARGETS)
        .map(|&t| crate::target_spec(t).map(|(_, _, rom)| (t, rom)))
        .collect()
}

fn build_kit(out: &Path, force: bool) -> Result<Manifest, String> {
    let guide = fs::read_to_string(GUIDE).map_err(|e| format!("{GUIDE}: {e}"))?;
    let sections = parse_guide(&guide)?;
    let targets = kit_targets()?;
    check_coverage(&sections, &targets)?;
    prepare_out(out, &targets, force)?;

    crate::ci::fetch_models()?;
    verb(&["build-all"])?;
    let inputs = Path::new(INPUTS);
    let drawings = inputs.join("drawings");
    let dict = inputs.join("cmudict.dict");
    verb(&["imagine", "fetch", &drawings.display().to_string()])?;
    crate::ci::fetch_pinned(crate::ci::CMUDICT_URL, &dict, crate::ci::CMUDICT_BYTES, crate::voice_model::DIGEST, 90)?;
    let work = RunDirectory::create(inputs)?;
    let decoder = work.0.join("decoder");
    verb(&["imagine", "illustrate", &drawings.display().to_string(), &decoder.display().to_string()])?;
    for t in IMAGE_TARGETS {
        verb(&["build", "--target", t, "--image-model", &decoder.display().to_string(), "--out-dir", "build", "--force"])?;
    }
    for t in VOICE_TARGETS {
        verb(&["build", "--target", t, "--voice-dictionary", &dict.display().to_string(), "--out-dir", "build", "--force"])?;
    }

    let stage = RunDirectory::create(inputs)?;
    let destination = out;
    let out = &stage.0;
    let mut roms = Vec::new();
    for (target, rom) in &targets {
        let path = Path::new("build").join(rom);
        verb(&["rom-check", &path.display().to_string()])?;
        let section = sections
            .iter()
            .find(|s| s.roms.iter().any(|r| format!("{r}.nes") == *rom))
            .ok_or_else(|| format!("{GUIDE} has no section for {rom}"))?;
        let data = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let report = verify_nes2_file(&path)?;
        let board = match report.mapper {
            1 => "SXROM (MMC1)",
            5 => "EWROM (MMC5)",
            m => return Err(format!("{rom}: mapper {m} is not a supported board")),
        };
        fs::write(out.join(rom), &data).map_err(|e| format!("{}: {e}", out.join(rom).display()))?;
        roms.push(Entry {
            rom: rom.to_string(),
            target: target.to_string(),
            title: section.title.clone(),
            sha256: sha256_hex(&data),
            bytes: data.len() as u64,
            mapper: report.mapper,
            board: board.into(),
            prg_rom_kib: report.prg_rom_bytes / 1024,
            prg_ram_kib: (report.prg_ram_bytes + report.prg_nvram_bytes) / 1024,
            chr_rom_kib: report.chr_rom_bytes / 1024,
            chr_ram_kib: (report.chr_ram_bytes + report.chr_nvram_bytes) / 1024,
            battery: report.has_battery,
            summary: section.summary.clone(),
            controls: section.controls.clone(),
            try_this: section.try_this.clone(),
            self_check: "rom-check passed".into(),
        });
    }
    let manifest = Manifest { schema: "tokens4nes-playtest-kit-1".into(), guide: GUIDE.into(), roms };
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())? + "\n";
    fs::write(out.join("manifest.json"), json).map_err(|e| e.to_string())?;
    fs::write(out.join("MANIFEST.md"), markdown(&manifest)).map_err(|e| e.to_string())?;
    let sums: String = manifest.roms.iter().map(|e| format!("{}  {}\n", e.sha256, e.rom)).collect();
    fs::write(out.join("SHA256SUMS"), sums).map_err(|e| e.to_string())?;
    let files: Vec<_> = targets.iter().map(|(_, rom)| *rom)
        .chain(["manifest.json", "MANIFEST.md", "SHA256SUMS"])
        .map(|name| (out.join(name), destination.join(name))).collect();
    let pairs: Vec<_> = files.iter().map(|(a,b)| (a.as_path(), b.as_path())).collect();
    crate::run_directory::publish(&pairs, force, None)?;
    println!("playtest kit: {} ROMs, MANIFEST.md, manifest.json and SHA256SUMS in {}", manifest.roms.len(), destination.display());
    Ok(manifest)
}

/// Create `out`, or reuse it when it is empty. With `--force`, only the files
/// this command writes may already be there; anything else stops the run.
fn prepare_out(out: &Path, targets: &[(&str, &str)], force: bool) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    let ours = |name: &str| {
        ["manifest.json", "MANIFEST.md", "SHA256SUMS"].contains(&name) || targets.iter().any(|(_, r)| *r == name)
    };
    for entry in fs::read_dir(out).map_err(|e| e.to_string())? {
        let name = entry.map_err(|e| e.to_string())?.file_name().to_string_lossy().into_owned();
        if !force || !ours(&name) {
            return Err(format!("{} is not empty ({name}); pick a new directory or pass --force to replace a previous kit", out.display()));
        }
    }
    Ok(())
}

/// The guide must describe exactly the cartridges the kit builds.
fn check_coverage(sections: &[Section], targets: &[(&str, &str)]) -> Result<(), String> {
    for (_, rom) in targets {
        let n = sections.iter().filter(|s| s.roms.iter().any(|r| format!("{r}.nes") == *rom)).count();
        if n != 1 {
            return Err(format!("{GUIDE} describes {rom} in {n} sections; expected exactly one"));
        }
    }
    for s in sections {
        for r in &s.roms {
            if !targets.iter().any(|(_, rom)| *rom == format!("{r}.nes")) {
                return Err(format!("{GUIDE} section {} names {r}, which the kit does not build", s.title));
            }
        }
    }
    Ok(())
}

/// Read the `## Cartridges` part of the guide. Each `### Title (`a_sxrom`, `_mmc5`)`
/// heading names its ROMs; a name starting with `_` replaces the first name's
/// board suffix. The body holds a summary, a `Controls:` line and a `Try:` line.
fn parse_guide(text: &str) -> Result<Vec<Section>, String> {
    let body = text
        .split_once("\n## Cartridges\n")
        .map(|(_, b)| b)
        .ok_or_else(|| format!("{GUIDE} has no ## Cartridges section"))?;
    let body = body.split("\n## ").next().unwrap_or(body);
    let mut sections = Vec::new();
    for chunk in body.split("\n### ").skip(1) {
        let (heading, rest) = chunk.split_once('\n').unwrap_or((chunk, ""));
        let (title, names) = heading
            .split_once(" (")
            .ok_or_else(|| format!("{GUIDE}: heading {heading:?} has no (`rom`) list"))?;
        let names: Vec<&str> = names.trim_end_matches(')').split(", ").map(|n| n.trim_matches('`')).collect();
        let first = names.first().copied().unwrap_or_default();
        let stem = first.strip_suffix("_sxrom").or_else(|| first.strip_suffix("_mmc5")).unwrap_or(first);
        let roms = names
            .iter()
            .map(|n| if n.starts_with('_') { format!("{stem}{n}") } else { n.to_string() })
            .collect();
        let (mut summary, mut controls, mut try_this) = (Vec::new(), None, None);
        for line in rest.lines().map(str::trim).filter(|l| !l.is_empty()) {
            if let Some(c) = line.strip_prefix("Controls: ") {
                controls = Some(c.to_string());
            } else if let Some(t) = line.strip_prefix("Try: ") {
                try_this = Some(t.to_string());
            } else {
                summary.push(line);
            }
        }
        let missing = |what: &str| format!("{GUIDE}: section {title} has no {what}: line");
        sections.push(Section {
            title: title.to_string(),
            roms,
            summary: summary.join(" "),
            controls: controls.ok_or_else(|| missing("Controls"))?,
            try_this: try_this.ok_or_else(|| missing("Try"))?,
        });
    }
    if sections.is_empty() {
        return Err(format!("{GUIDE} lists no cartridges"));
    }
    Ok(sections)
}

fn markdown(m: &Manifest) -> String {
    let mut s = String::from(
        "# Tokens4NES playtest kit\n\nBuilt by `tokens4nes-cli playtest-kit` from this repository's sources. Every ROM passed `rom-check`. \
         Notes for each cartridge and the report template are in `docs/playtest-guide.md`. Keep this file with your notes so each comment \
         points at an exact image, and see `docs/homebrew-release-policy.md` before giving a ROM to anyone else.\n\n\
         | ROM | Board | Battery | SHA-256 |\n| --- | --- | --- | --- |\n",
    );
    for e in &m.roms {
        s.push_str(&format!(
            "| `{}` | mapper {} {}, {} KiB PRG, {} KiB PRG-RAM, {} | {} | `{}` |\n",
            e.rom,
            e.mapper,
            e.board,
            e.prg_rom_kib,
            e.prg_ram_kib,
            if e.chr_rom_kib > 0 { format!("{} KiB CHR-ROM", e.chr_rom_kib) } else { format!("{} KiB CHR-RAM", e.chr_ram_kib) },
            if e.battery { "yes" } else { "no" },
            e.sha256
        ));
    }
    for e in &m.roms {
        s.push_str(&format!(
            "\n## {} (`{}`)\n\n{}\n\n- Controls: {}\n- Try: {}\n- Self-check: {}\n",
            e.title, e.rom, e.summary, e.controls, e.try_this, e.self_check
        ));
    }
    s
}

/// The `ci playtest-kit` stage: build the kit in a temporary directory, then
/// require every stock-set ROM in the manifest to match what `ci build-all`
/// left in `build/`, and every copied ROM and SHA256SUMS line to match the manifest.
pub(crate) fn ci_check() -> Result<(), String> {
    let mut from_build_all = Vec::new();
    for t in crate::ALL_TARGETS {
        let (_, _, rom) = crate::target_spec(t)?;
        let path = Path::new("build").join(rom);
        let data = fs::read(&path).map_err(|e| format!("{}: {e}; run ci build-all first", path.display()))?;
        from_build_all.push((rom, sha256_hex(&data)));
    }
    let run = RunDirectory::create(&std::env::temp_dir())?;
    let out = run.0.join("kit");
    let built = build_kit(&out, false)?;
    let manifest: Manifest = serde_json::from_slice(&fs::read(out.join("manifest.json")).map_err(|e| e.to_string())?)
        .map_err(|e| format!("manifest.json: {e}"))?;
    if manifest.roms != built.roms {
        return Err("manifest.json does not read back as written".into());
    }
    let targets = kit_targets()?;
    if manifest.roms.len() != targets.len() {
        return Err(format!("manifest lists {} ROMs, expected {}", manifest.roms.len(), targets.len()));
    }
    for (rom, sha) in &from_build_all {
        let entry = manifest.roms.iter().find(|e| e.rom == *rom).ok_or_else(|| format!("manifest is missing {rom}"))?;
        if entry.sha256 != *sha {
            return Err(format!("{rom}: kit SHA-256 {} differs from build-all {sha}", entry.sha256));
        }
    }
    let copy = run.0.join("copy");
    fs::create_dir(&copy).map_err(|e| e.to_string())?;
    let mut sums = String::new();
    for e in &manifest.roms {
        let got = sha256_hex(&fs::read(out.join(&e.rom)).map_err(|err| err.to_string())?);
        if got != e.sha256 {
            return Err(format!("{}: copied ROM SHA-256 {got} differs from the manifest {}", e.rom, e.sha256));
        }
        if e.title.is_empty() || e.controls.is_empty() || e.try_this.is_empty() {
            return Err(format!("{}: incomplete manifest entry", e.rom));
        }
        fs::copy(out.join(&e.rom), copy.join(&e.rom)).map_err(|err| err.to_string())?;
        boot_check(&copy.join(&e.rom), e)?;
        sums.push_str(&format!("{}  {}\n", e.sha256, e.rom));
    }
    verify_copy(&out, &copy)?;
    if fs::read_to_string(out.join("SHA256SUMS")).map_err(|e| e.to_string())? != sums {
        return Err("SHA256SUMS disagrees with manifest.json".into());
    }
    println!(
        "playtest kit: {} ROMs; the {} stock-set hashes equal build-all's and every copy matches its manifest entry",
        manifest.roms.len(),
        from_build_all.len()
    );
    Ok(())
}

/// Trust the local build manifest only. A flash card needs just the ROMs.
/// Never resolve a path supplied by JSON or execute a copied image here.
fn verify_copy(original: &Path, copy: &Path) -> Result<(), String> {
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(original.join("manifest.json")).map_err(|e| format!("original manifest: {e}"))?,
    )
    .map_err(|e| format!("original manifest: {e}"))?;
    let targets = kit_targets()?;
    if manifest.schema != "tokens4nes-playtest-kit-1" || manifest.roms.len() != targets.len() {
        return Err("unexpected kit schema or cartridge count".into());
    }
    for (target, rom) in targets {
        let entry = manifest
            .roms
            .iter()
            .find(|e| e.rom == rom && e.target == target)
            .ok_or_else(|| format!("original manifest missing {target} ({rom})"))?;
        let path = copy.join(rom);
        let meta = path
            .symlink_metadata()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if !meta.is_file() || meta.len() != entry.bytes || meta.len() > 1024 * 1024 {
            return Err(format!(
                "{rom}: expected a regular file of {} bytes",
                entry.bytes
            ));
        }
        let data = fs::read(&path).map_err(|e| format!("{rom}: {e}"))?;
        if sha256_hex(&data) != entry.sha256 {
            return Err(format!("{rom}: SHA-256 differs from original kit"));
        }
        crate::nes2::verify_nes2_bytes(rom, &data)?;
    }
    println!("{} copied ROMs match the original kit", manifest.roms.len());
    Ok(())
}

/// Only exercise freshly assembled CI images. Compare the entire visible frame
/// after release and after a second press, including palette and sprite output.
fn boot_check(path: &Path, entry: &Entry) -> Result<(), String> {
    use crate::nes_emu::{RunConfig, power_fill, run_nes_image};
    let data = fs::read(path).map_err(|e| e.to_string())?;
    let target = entry.target.as_str();
    let key = match target {
        "stock-sxrom" | "stock-mmc5" | "signal-voice" => 0x20, // Select
        "comet-dispatch" => 4,                                 // Down
        "game-image" => 1,                                     // Right
        _ => 0x10,                                             // Start
    };
    let boot = |power_seed: Option<u64>, pad_events| -> Result<Vec<u8>, String> {
        let sram_in = power_seed.filter(|_| entry.battery).map(|seed| {
            let mut save = vec![0; 32768];
            power_fill(&mut (seed ^ 0xa55a), &mut save);
            save
        });
        let result = run_nes_image(
            &data,
            RunConfig {
                power_seed,
                pad_events,
                sram_in,
                max_frames: 300,
                capture_frame_at: Some(300),
                ..Default::default()
            },
        )
        .map_err(|e| format!("{target} seed {power_seed:?}: {e}"))?;
        result
            .captured_fb
            .ok_or_else(|| format!("{target} missing frame"))
    };
    let idle = boot(None, vec![])?;
    let fresh = boot(None, vec![(270, key), (275, 0)])?;
    if idle == fresh {
        return Err(format!("{target}: fresh press had no visible effect"));
    }
    for seed in [0, 42, 0xdeadbeef] {
        if boot(Some(seed), vec![(1, key), (250, 0)])? != idle {
            return Err(format!(
                "{target} seed {seed}: held key or dirty RAM changed idle frame"
            ));
        }
        if boot(Some(seed), vec![(1, key), (250, 0), (270, key), (275, 0)])? != fresh {
            return Err(format!(
                "{target} seed {seed}: press after release differs from clean boot"
            ));
        }
    }
    let chord = key | 0xf0;
    if boot(Some(42), vec![(1, chord), (250, 0)])? != idle
        || boot(Some(42), vec![(1, chord), (250, 0), (270, key), (275, 0)])? != fresh
    {
        return Err(format!("{target}: held boot chord {chord:02x} changed idle or fresh response"));
    }
    println!("{target}: held, release and fresh press matched on three seeds, boot chord matched on seed 42");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guide_sections_expand_suffixes_and_split_fields() {
        let text = "# G\n\n## Cartridges\n\nCommon text.\n\n### Midnight Signal (`midnight_signal_sxrom`, `_mmc5`, `_ja_sxrom`)\nA mystery.\n\nControls: A plays.\n\nTry: Both endings.\n\n### Stock terminal (`tokens4nes_sxrom`, `tokens4nes_mmc5`)\nA story.\nControls: Left opens postcards.\nTry: Note the CRC.\n\n## Later\nignored\n";
        let s = parse_guide(text).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].roms, ["midnight_signal_sxrom", "midnight_signal_mmc5", "midnight_signal_ja_sxrom"]);
        assert_eq!((s[0].summary.as_str(), s[0].controls.as_str(), s[0].try_this.as_str()), ("A mystery.", "A plays.", "Both endings."));
        assert_eq!(s[1].roms, ["tokens4nes_sxrom", "tokens4nes_mmc5"]);
        assert!(parse_guide("# G\n## Cartridges\n\n### X (`x_sxrom`)\nNo fields.\n").unwrap_err().contains("Controls"));
    }

    #[test]
    fn repository_guide_covers_every_kit_rom() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let guide = fs::read_to_string(root.join(GUIDE)).unwrap();
        check_coverage(&parse_guide(&guide).unwrap(), &kit_targets().unwrap()).unwrap();
    }

    #[test]
    fn output_directory_must_be_empty_unless_forced_over_a_kit() {
        let run = RunDirectory::create(&std::env::temp_dir()).unwrap();
        let targets = [("museum", "museum_sxrom.nes")];
        prepare_out(&run.0.join("new"), &targets, false).unwrap();
        fs::write(run.0.join("new/museum_sxrom.nes"), b"x").unwrap();
        assert!(prepare_out(&run.0.join("new"), &targets, false).is_err());
        prepare_out(&run.0.join("new"), &targets, true).unwrap();
        fs::write(run.0.join("new/notes.txt"), b"keep").unwrap();
        assert!(prepare_out(&run.0.join("new"), &targets, true).is_err());
    }
}
