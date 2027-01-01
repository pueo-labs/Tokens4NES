//! Checks on the shelf that only this kit can make: against the crates this
//! kit already uses, and that the shelf stays fit for the other kits.

use super::shelf::json::{Value, object, parse};
use super::shelf::paths::Project;
use super::shelf::png::{self, Image, Pixels};
use super::shelf::{hash, sources};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::{DeflateEncoder, ZlibEncoder};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const SHELF: &str = "tools/tokens4nes-cli/src/t4/shelf";

fn shelf_files() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root().join(SHELF))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// Data of several kinds: empty, flat, patterned and noise.
fn samples() -> Vec<Vec<u8>> {
    let noise = super::shelf::route::Fill::Random(3).bytes(70_000);
    let text = include_str!("shelf/png.rs").as_bytes().to_vec();
    let steps = (0..50_000u32).map(|i| (i / 300 % 7 * 31) as u8).collect();
    vec![vec![], vec![9], vec![0; 100_000], text, steps, noise]
}

#[test]
fn sha256_agrees_with_sha2() {
    use sha2::{Digest, Sha256};
    let noise = super::shelf::route::Fill::Random(1).bytes(300);
    let lengths = (0..300).map(|length| noise[..length].to_vec());
    for data in lengths.chain(samples()) {
        assert_eq!(hash::sha256(&data)[..], Sha256::digest(&data)[..]);
    }
}

#[test]
fn unpacking_agrees_with_flate2() {
    for data in samples() {
        for level in 0..=9 {
            let level = Compression::new(level);
            let mut packer = ZlibEncoder::new(Vec::new(), level);
            packer.write_all(&data).unwrap();
            let packed = packer.finish().unwrap();
            assert!(png::unzip(&packed, data.len()).unwrap() == data);
            if let Some(less) = data.len().checked_sub(1) {
                assert!(png::unzip(&packed, less).is_err());
            }

            let mut packer = DeflateEncoder::new(Vec::new(), level);
            packer.write_all(&data).unwrap();
            let mut packed = packer.finish().unwrap();
            let used = packed.len();
            packed.extend(b"more");
            let (out, took) = png::inflate(&packed, data.len()).unwrap();
            assert!(out == data && took == used);
        }
        let mut out = Vec::new();
        let packed = png::zip(&data);
        ZlibDecoder::new(&packed[..]).read_to_end(&mut out).unwrap();
        assert!(out == data);
    }
}

#[test]
fn damaged_data_never_unpacks_to_something_else() {
    let data = &samples()[3][..3000];
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::best());
    packer.write_all(data).unwrap();
    let packed = packer.finish().unwrap();
    for at in 0..packed.len() {
        for bit in 0..8 {
            let mut bad = packed.clone();
            bad[at] ^= 1 << bit;
            if let Ok(out) = png::unzip(&bad, data.len()) {
                assert!(out == data, "byte {at} bit {bit}");
            }
        }
    }
}

#[test]
fn pictures_agree_with_the_kits_own_reader() {
    let folder = root().join("docs/captures");
    let mut folders = vec![folder];
    let mut count = 0;
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "png") || count == 60 {
                continue;
            }
            let bytes = std::fs::read(&path).unwrap();
            let Ok((width, height, rgb)) = crate::save::png_decode(&bytes) else {
                continue;
            };
            let ours = png::read(&bytes).unwrap();
            assert_eq!((ours.width, ours.height), (width, height));
            let colors: Vec<u8> = ours
                .colors()
                .iter()
                .flat_map(|c| [c[0], c[1], c[2]])
                .collect();
            assert!(colors == rgb, "{}", path.display());

            let image = Image::from_rgb(width, height, &rgb).unwrap();
            let again = png::write(&image).unwrap();
            assert!(crate::save::png_decode(&again).unwrap() == (width, height, rgb));
            count += 1;
        }
    }
    assert!(count >= 20, "only {count} pictures were compared");
}

#[test]
fn indexed_pictures_keep_their_palette() {
    let palette = vec![[1, 2, 3, 255], [4, 5, 6, 255], [7, 8, 9, 0]];
    let indexes = vec![2, 1, 0, 0, 1, 2];
    let image = Image {
        width: 3,
        height: 2,
        pixels: Pixels::Indexed { palette, indexes },
    };
    assert_eq!(png::read(&png::write(&image).unwrap()).unwrap(), image);
}

#[test]
fn json_agrees_with_serde_json() {
    let text = "a \"b\" \\ \n\t\u{1}\u{7f}\u{e9}\u{1f600}";
    let value = object([
        (text, text.into()),
        ("numbers", vec![0.1, -3.0, 1e300, 5e-324, 9e15].into()),
        ("rest", Value::List(vec![Value::Null, true.into()])),
    ]);
    let theirs: serde_json::Value = serde_json::from_str(&value.to_string()).unwrap();
    assert_eq!(theirs[text], text);
    assert_eq!(theirs["numbers"][0], 0.1);
    assert_eq!(
        parse(&theirs.to_string()).unwrap().get("rest"),
        value.get("rest")
    );
    for text in [
        "1 ",
        "[1,2",
        "{\"a\":}",
        "nul",
        "\"\\ud800\"",
        "1e5",
        "-0",
        "[[]]",
        "00",
    ] {
        let theirs = serde_json::from_str::<serde_json::Value>(text).is_ok();
        assert_eq!(parse(text).is_ok(), theirs, "{text}");
    }
}

#[test]
fn every_shelf_file_is_listed_and_unchanged() {
    let kit = Project::open(&root()).unwrap();
    let findings = sources::check(&kit).unwrap();
    assert!(findings.is_empty(), "{findings:#?}");
    let (rows, _) = sources::parse(&kit.read_text(sources::LIST).unwrap());
    for name in shelf_files() {
        let path = format!("{SHELF}/{name}");
        assert!(rows.iter().any(|row| row.path == path), "{path}");
    }
}

/// The other kits copy these files as they are.
#[test]
fn the_shelf_knows_no_machine_and_needs_no_crate() {
    let machines = [
        "nes",
        "snes",
        "famicom",
        "mmc1",
        "mmc5",
        "ca65",
        "6502",
        "65816",
        "amiga",
        "68000",
        "commodore",
        "c64",
        "gba",
        "gameboy",
        "rgbds",
        "sid",
        "paula",
        "nametable",
    ];
    for name in shelf_files() {
        let text = std::fs::read_to_string(root().join(SHELF).join(&name)).unwrap();
        for (number, line) in text.lines().enumerate() {
            let at = format!("{name}:{}: {line}", number + 1);
            if let Some(path) = line.trim_start().strip_prefix("use ") {
                let allowed = ["std::", "super::"].iter().any(|own| path.starts_with(own));
                assert!(allowed, "{at}");
            }
            assert!(!line.contains("crate::"), "{at}");
            let words = line.to_lowercase();
            let mut words = words.split(|c: char| !c.is_ascii_alphanumeric());
            // A finding is shown with a rule name, and those begin with a machine.
            let example = line.contains("Its meaning never changes");
            assert!(
                example || !words.any(|word| machines.contains(&word)),
                "{at}"
            );
        }
    }
}
