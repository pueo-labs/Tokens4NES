//! Read and write the versioned NES pixel decoder, and stage its mapper banks.
pub mod learn;
mod refine;
use crate::nes2::sha256_hex;
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

pub(crate) fn bounded_file(path: &Path, size: usize) -> Result<Vec<u8>, String> {
    if !fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err("expected a regular file".into());
    }
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("expected a regular file".into());
    }
    let mut bytes = Vec::with_capacity(size);
    file.take(size as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() != size {
        return Err(format!("expected {size} bytes at {}", path.display()));
    }
    Ok(bytes)
}

pub(crate) const LAYERS: &[u8] = b"INK2";
pub(crate) fn layered(model: &[u8]) -> bool {
    model.get(learn::BYTES..) == Some(LAYERS)
}

pub fn load(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    let old = 79 + learn::BYTES;
    let expected = if size == (old + LAYERS.len()) as u64 {
        old + LAYERS.len()
    } else {
        old
    };
    let raw = bounded_file(path, expected)?;
    let header = b"NES-IMAGINE-1\n";
    if !raw.starts_with(header) || (expected != old && !layered(&raw[79..])) {
        return Err("invalid Imagine model header or size".into());
    }
    let p = header.len() + 65;
    if raw[p - 1] != b'\n' || raw[header.len()..p - 1] != *sha256_hex(&raw[p..]).as_bytes() {
        return Err("Imagine decoder digest mismatch".into());
    }
    Ok(raw[p..].to_vec())
}

pub fn stage(model: &[u8], dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (n, bank) in model.chunks(16384).enumerate() {
        fs::write(dir.join(format!("imagine_{n:02}.bin")), bank).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn save(dest: &Path, bytes: &[u8]) -> Result<String, String> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = crate::run_directory::RunDirectory::create(parent)?;
    let hash = sha256_hex(bytes);
    let tmp = temporary.0.join("decoder");
    let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    writeln!(file, "NES-IMAGINE-1\n{hash}")
        .and_then(|_| file.write_all(bytes))
        .map_err(|e| e.to_string())?;
    drop(file);
    fs::hard_link(tmp, dest).map_err(|e| e.to_string())?;
    Ok(hash)
}
pub fn run(args: &[String]) -> Result<(), String> {
    match args {
        [op, dir] if op == "fetch" => learn::fetch(Path::new(dir)),
        [op, dir, model] if op == "grade" => {
            let weights = load(Path::new(model))?;
            let mut report = learn::grade(Path::new(dir), &weights)?;
            if layered(&weights) {
                report["comparison"] = refine::layered_comparison(Path::new(dir), &weights)?;
                report["sketch_labels_sha256"] = sha256_hex(include_bytes!("../../../test/imagine/sketches.txt")).into();
            }
            println!("{report}");
            Ok(())
        }
        [op, dir, out] if op == "refine" => {
            let (decoder, report) = refine::compare(Path::new(dir))?;
            save(Path::new(out), &decoder)?;
            println!("{report}");
            Ok(())
        }
        [op, dir, out] if op == "train" || op == "illustrate" => {
            let dest = Path::new(out);
            let bytes = if op == "illustrate" {
                learn::illustrate(Path::new(dir))?
            } else {
                learn::train(Path::new(dir))?
            };
            let hash = save(dest, &bytes)?;
            println!(
                "Imagine decoder {hash}, {} payload bytes, 32x32 pixels and four palette scores",
                bytes.len()
            );
            Ok(())
        }
        _ => {
            Err("imagine fetch <drawing-directory> | train <drawing-directory> <new-model> | illustrate <drawing-directory> <new-model> | grade <drawing-directory> <model> | refine <drawing-directory> <new-model>".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn decoder_requires_exact_length_and_verified_payload() {
        let run = crate::run_directory::RunDirectory::create(&std::env::temp_dir()).unwrap();
        let path = run.0.join("model");
        let payload = vec![0; learn::BYTES];
        let mut file = format!("NES-IMAGINE-1\n{}\n", sha256_hex(&payload)).into_bytes();
        file.extend(&payload);
        fs::write(&path, &file).unwrap();
        assert_eq!(load(&path).unwrap(), payload);
        file[79] ^= 1;
        fs::write(&path, &file).unwrap();
        assert!(load(&path).unwrap_err().contains("digest"));
        file.push(0);
        fs::write(&path, &file).unwrap();
        assert!(load(&path).unwrap_err().contains("expected"));
        assert!(load(&run.0).is_err());
    }
}

#[cfg(test)]
mod layer_header {
    use super::*;

    #[test]
    fn layered_models_require_a_known_and_authenticated_trailer() {
        let dir = crate::run_directory::RunDirectory::create(&std::env::temp_dir()).unwrap();
        let path = dir.0.join("model");
        let mut data = vec![0; learn::BYTES];
        data.extend_from_slice(LAYERS);
        save(&path, &data).unwrap();
        assert_eq!(load(&path).unwrap(), data);
        let mut raw = fs::read(&path).unwrap();
        raw[79] ^= 1;
        fs::write(&path, &raw).unwrap();
        assert!(load(&path).unwrap_err().contains("digest"));
        *data.last_mut().unwrap() = 0;
        let wrong = dir.0.join("unknown");
        save(&wrong, &data).unwrap();
        assert!(load(&wrong).unwrap_err().contains("header"));
    }
}
