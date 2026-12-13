//! Fit native background tiles on complete games, then bound reconstruction on unseen games.
use super::{NesState, PadSession, png_rgb24};
use crate::{
    imagine::bounded_file,
    nes2::sha256_hex,
    run_directory::{RunDirectory, publish},
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

type Tile = [u8; 16];
type Scene = (&'static str, u32, &'static [(u32, u8)]);
const TRAIN: &[Scene] = &[
    ("midnight_signal", 210, &[]),
    ("low_water", 260, &[(220, 1)]),
    (
        "comet_dispatch",
        293,
        &[(131, 128), (143, 4), (181, 128), (193, 4), (231, 128)],
    ),
    ("museum", 248, &[(220, 4)]),
    ("signal_chat", 290, &[(220, 4)]),
    ("prompt_painter", 480, &[(220, 2), (230, 128)]),
    ("intermission_club", 360, &[(230, 128)]),
];
const TEST: &[Scene] = &[
    ("turtle", 650, &[(120, 128), (360, 32)]),
    ("tin_roof", 80, &[(30, 16)]),
    ("second_shift", 190, &[]),
];
const SOLID: [Tile; 4] = [[0; 16], planes(255, 0), planes(0, 255), [255; 16]];

const fn planes(low: u8, high: u8) -> Tile {
    [
        low, low, low, low, low, low, low, low, high, high, high, high, high, high, high, high,
    ]
}

fn distance(a: &Tile, b: &Tile) -> usize {
    (0..8)
        .map(|i| ((a[i] ^ b[i]) | (a[i + 8] ^ b[i + 8])).count_ones() as usize)
        .sum()
}

fn nearest(target: &Tile, vocab: &[Tile]) -> (usize, usize) {
    vocab
        .iter()
        .enumerate()
        .map(|(id, tile)| (distance(target, tile), id))
        .min()
        .unwrap()
}

fn fit(hist: &BTreeMap<Tile, usize>) -> Vec<Tile> {
    // Include both reflections as actual stored CHR candidates. Background tile IDs have no flip bits.
    let mut augmented = BTreeMap::<Tile, usize>::new();
    for (tile, count) in hist {
        for (horizontal, vertical) in [(false, false), (true, false), (false, true), (true, true)] {
            let reflected = std::array::from_fn(|i| {
                let value = tile[if vertical { i ^ 7 } else { i }];
                if horizontal {
                    value.reverse_bits()
                } else {
                    value
                }
            });
            *augmented.entry(reflected).or_default() += count;
        }
    }
    let mut candidates: Vec<_> = augmented
        .into_iter()
        .map(|(tile, frequency)| {
            let (error, _) = nearest(&tile, &SOLID);
            (tile, frequency, error)
        })
        .collect();
    let mut vocab = SOLID.to_vec();
    while vocab.len() < 192 {
        let Some(&(tile, _, _)) =
            candidates
                .iter()
                .filter(|(_, _, e)| *e > 0)
                .max_by_key(|(tile, n, e)| {
                    (e * (1 + n.ilog2() as usize), *n, std::cmp::Reverse(*tile))
                })
        else {
            break;
        };
        vocab.push(tile);
        for (other, _, error) in &mut candidates {
            *error = (*error).min(distance(other, &tile));
        }
    }
    vocab
}

struct Frame {
    nes: NesState,
    tiles: Vec<Tile>,
    nametable: usize,
    bank: usize,
    identity: Value,
}
impl Frame {
    fn read(root: &Path, (name, end, taps): Scene) -> Result<Self, String> {
        let file = format!("{name}_sxrom.nes");
        let raw = bounded_file(&root.join("build").join(&file), 16 + 512 * 1024)?;
        crate::nes2::verify_sxrom_bytes(&file, &raw)?;
        let mut pad = PadSession::open(&raw)?;
        for &(at, mask) in taps {
            pad.advance(0, at - pad.frame())?;
            pad.advance(mask, 2)?;
        }
        pad.advance(0, end - pad.frame())?;
        let mut nes = pad.0;
        if nes.ppumask & 8 == 0 {
            return Err(format!("background disabled for {file}"));
        }
        nes.ppumask &= !16;
        let nametable = usize::from(nes.ppuctrl & 2 != 0) * 1024;
        let bank = usize::from(nes.ppuctrl & 16 != 0) * 4096;
        let tiles: Vec<Tile> = nes.nametable[nametable..nametable + 960]
            .iter()
            .map(|id| {
                let pos = bank + usize::from(*id) * 16;
                nes.chr_mem[pos..pos + 16].try_into().unwrap()
            })
            .collect();
        let identity = json!({"rom":file,"rom_sha256":sha256_hex(&raw),"frame":end,"two_frame_taps":taps,
            "background_sha256":sha256_hex(&nes.render_rgb24()),"tile_stream_sha256":sha256_hex(tiles.as_flattened())});
        Ok(Self {
            nes,
            tiles,
            nametable,
            bank,
            identity,
        })
    }

    fn diagnostic(&mut self, vocab: &[Tile]) -> Result<Vec<u8>, String> {
        let original = self.nes.render_rgb24();
        for (i, tile) in self.tiles.iter().enumerate() {
            let pos = self.bank + usize::from(self.nes.nametable[self.nametable + i]) * 16;
            let (_, id) = nearest(tile, vocab);
            self.nes.chr_mem[pos..pos + 16].copy_from_slice(&vocab[id]);
        }
        let candidate = self.nes.render_rgb24();
        // Preserve both images at full pixel resolution using separate PNGs.
        if original == candidate {
            return Err("expected a visible held-out reconstruction error".into());
        }
        png_rgb24::<1>(&candidate)
    }
}

#[derive(Default, serde::Serialize)]
struct Score {
    cells: usize,
    exact_tiles: usize,
    matching_pixels: usize,
    total_pixels: usize,
}
impl Score {
    fn observe(&mut self, error: usize) {
        self.cells += 1;
        self.exact_tiles += usize::from(error == 0);
        self.matching_pixels += 64 - error;
        self.total_pixels += 64;
    }
}
#[derive(Default, serde::Serialize)]
struct Measures {
    all: Score,
    nonuniform: Score,
    unseen_nonuniform: Score,
}
impl Measures {
    fn observe(&mut self, tile: &Tile, error: usize, hist: &BTreeMap<Tile, usize>) {
        self.all.observe(error);
        if !SOLID.contains(tile) {
            self.nonuniform.observe(error);
            if !hist.contains_key(tile) {
                self.unseen_nonuniform.observe(error);
            }
        }
    }
}

pub(crate) fn run(root: &Path, dest: Option<&Path>) -> Result<(), String> {
    use crate::holdout::TILE_STREAMS;
    if !TEST.iter().map(|s|s.0).eq(TILE_STREAMS.map(|(name,_)|name)) || TRAIN.iter().any(|s| TEST.iter().any(|t| s.0==t.0)) {
        return Err("tile training or test partition changed".into());
    }
    let mut training = Vec::new();
    let mut hist = BTreeMap::new();
    for &scene in TRAIN {
        let frame = Frame::read(root, scene)?;
        if TILE_STREAMS.iter().any(|(_,sha)| frame.identity["tile_stream_sha256"]==*sha) {
            return Err("held-out tile stream in training".into());
        }
        training.push(frame.identity);
        for tile in frame.tiles {
            *hist.entry(tile).or_insert(0) += 1;
        }
    }
    let vocab = fit(&hist);
    if vocab.len() != 192 {
        return Err(format!("only {} unique candidates available", vocab.len()));
    }
    let sizes = [4, 64, 128, 192];
    let mut totals: [Measures; 4] = std::array::from_fn(|_| Measures::default());
    let mut heldout = Vec::new();
    let mut files = Vec::new();
    for (&scene,(_,sha)) in TEST.iter().zip(TILE_STREAMS) {
        let mut frame = Frame::read(root, scene)?;
        if frame.identity["tile_stream_sha256"]!=sha {return Err(format!("{} test tile stream changed",scene.0));}
        let mut results = Vec::new();
        for (j, &size) in sizes.iter().enumerate() {
            let mut measures = Measures::default();
            let mut worst = (0, 0, 0);
            for (i, tile) in frame.tiles.iter().enumerate() {
                let (error, id) = nearest(tile, &vocab[..size]);
                measures.observe(tile, error, &hist);
                totals[j].observe(tile, error, &hist);
                if error > worst.0 {
                    worst = (error, i, id);
                }
            }
            results.push(
                json!({"entries":size,"scores":measures,"worst_cell":{"incorrect_pixels":worst.0,
                "column":worst.1%32,"row":worst.1/32,"token":worst.2}}),
            );
        }
        heldout.push(json!({"source":frame.identity,"results":results}));
        if let Some(dir) = dest {
            let a = dir.join(format!("{}-source.png", scene.0));
            let b = dir.join(format!("{}-192.png", scene.0));
            files.push((a, png_rgb24::<1>(&frame.nes.render_rgb24())?));
            files.push((b, frame.diagnostic(&vocab)?));
        }
    }
    let summary:Vec<_> = sizes.iter().zip(&totals).map(|(&k, metrics)| json!({
        "entries":k,"pattern_bytes":16*k,"vocabulary_sha256":sha256_hex(vocab[..k].as_flattened()),"scores":metrics
    })).collect();
    let report = serde_json::to_string_pretty(&json!({"schema":1,"training":training,
        "training_unique_patterns":hist.len(),"heldout":heldout,"pooled":summary}))
    .map_err(|e| e.to_string())?;
    if let Some(dir) = dest {
        files.push((dir.join("report.json"), format!("{report}\n").into_bytes()));
        let stage = RunDirectory::create(&root.join("build"))?;
        let mut paths = Vec::new();
        for (i, (output, bytes)) in files.iter().enumerate() {
            let source = stage.0.join(i.to_string());
            fs::write(&source, bytes).map_err(|e| e.to_string())?;
            paths.push((source, output));
        }
        let pairs: Vec<_> = paths
            .iter()
            .map(|(a, b)| (a.as_path(), b.as_path()))
            .collect();
        publish(&pairs, true, Some(&root.join("build")))?;
    }
    println!("{report}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_index_distance_counts_a_changed_pixel_once() {
        let black = [0; 16];
        let mut spot = black;
        spot[0] = 0x80;
        spot[8] = 0x80;
        assert_eq!(distance(&spot, &black), 1);
        assert_eq!(nearest(&spot, &SOLID), (1, 0));
        assert!(!SOLID.contains(&spot));
        assert_eq!(distance(&SOLID[1], &SOLID[2]), 64);
    }
}
