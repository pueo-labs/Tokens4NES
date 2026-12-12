//! Compare offline art treatments on the cartridge's own title frame.
use super::{PadSession, png_rgb24};
use std::{fs, path::Path};

pub(crate) fn compare(rom: &Path, output: &Path) -> Result<(), String> {
    let mut session = PadSession::open(&fs::read(rom).map_err(|e| e.to_string())?)?;
    session.advance(0, 210)?;
    let state = &mut session.0;
    let original = state.render_rgb24();
    let nt = usize::from(state.ppuctrl & 2 != 0) * 1024;
    let map = state.nametable[nt..nt + 960].to_vec();
    let beam = |tile: u8| (0x99..=0x9c).contains(&tile);
    let cells = map.iter().filter(|&&id| beam(id)).count();
    if cells != 5 {
        return Err(format!("expected five beam cells, found {cells}"));
    }
    let inspect = |name: &str, frame: &[u8]| -> Result<(usize, usize), String> {
        let mut inside = 0;
        let mut outside = 0;
        for (pixel, (a, b)) in original
            .as_chunks::<3>()
            .0
            .iter()
            .zip(frame.as_chunks::<3>().0)
            .enumerate()
        {
            if a != b {
                let tile = map[pixel / (256 * 8) * 32 + pixel % 256 / 8];
                if beam(tile) {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
        let image = png_rgb24::<1>(frame)?;
        fs::write(output.join(format!("beam-{name}.png")), image).map_err(|e| e.to_string())?;
        Ok((inside, outside))
    };
    inspect("original", &original)?;
    // Find the palette bank actually used by a beam cell. Dimming its brightest
    // color also affects every other tile sharing that entry.
    let cell = map.iter().position(|&id| beam(id)).unwrap();
    let (row, col) = (cell / 32, cell % 32);
    let attr = state.nametable[nt + 960 + row / 4 * 8 + col / 4];
    let bank = usize::from((attr >> ((row & 2) * 2 + (col & 2))) & 3) * 4;
    let bright = state.palette[bank + 3];
    state.palette[bank + 3] = state.palette[bank + 2];
    let shared = inspect("shared-palette", &state.render_rgb24())?;
    state.palette[bank + 3] = bright;
    // The already resident far-fade tile works on CHR-ROM and CHR-RAM alike.
    for (i, &id) in map.iter().enumerate() {
        if beam(id) {
            state.nametable[nt + i] = 0x9c;
        }
    }
    let local = inspect("tile-fade", &state.render_rgb24())?;
    println!(
        "beam on mapper {}: shared palette changed {} beam and {} other pixels; tile fade changed {} beam and {} other pixels",
        state.mapper, shared.0, shared.1, local.0, local.1
    );
    if shared != (64, 188) || local != (152, 0) {
        return Err("beam isolation comparison lost its positive or negative control".into());
    }
    Ok(())
}
