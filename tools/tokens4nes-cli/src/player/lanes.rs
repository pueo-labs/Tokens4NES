//! Read the three displayed dispatch lanes from the same RGB picture as the player.
use serde_json::{Value, json};

#[derive(Default, Debug, PartialEq)]
pub(super) struct Lanes {
    pub selection: Option<usize>,
    pub comet: Option<(usize, usize)>,
    gate: Option<usize>,
    pub complete: bool,
}

fn tile(pixels: &[u8], col: usize, row: usize) -> [u8; 8] {
    let mut mask = [0u8; 8];
    for (dy, line) in mask.iter_mut().enumerate() {
        let start = ((row * 8 + dy) * 256 + col * 8) * 3;
        for rgb in pixels[start..start + 24].as_chunks::<3>().0 {
            *line = (*line << 1) | u8::from(rgb != &pixels[..3]);
        }
    }
    mask
}

// Foreground masks calibrated from the publicly rendered screen at frames
// 205 and 224. They contain no color, memory addresses or wave schedule.
const RAIL: [u8; 8] = [0, 0, 0, 126, 0, 0, 0, 0];
const GATE: [u8; 8] = [24, 24, 24, 24, 24, 24, 24, 0];
const POINTER: [u8; 8] = [48, 24, 12, 6, 12, 24, 48, 0];
const COMET: [u8; 8] = [0, 128, 72, 60, 30, 14, 4, 0];
const FLARE: [u8; 8] = [136, 80, 44, 30, 63, 30, 12, 4];
const THREE: [u8; 8] = [60, 102, 6, 28, 6, 102, 60, 0];
const ZERO: [u8; 8] = [60, 102, 110, 118, 102, 102, 60, 0];

impl Lanes {
    pub(super) fn read(pixels: &[u8]) -> Self {
        let mut result = Self::default();
        let mut markers = Vec::new();
        let mut comets = Vec::new();
        let mut gates = [0u8; 22];
        for (lane, row) in [8, 11, 14].into_iter().enumerate() {
            let mut rails = 0;
            for (x, gate_votes) in gates.iter_mut().enumerate() {
                let mask = tile(pixels, x + 4, row);
                match mask {
                    RAIL => rails += 1,
                    GATE => {
                        rails += 1;
                        *gate_votes += 1;
                    }
                    COMET | FLARE => comets.push((lane, x)),
                    _ => return Self::default(),
                }
            }
            if rails < 19 {
                return Self::default();
            }
            match tile(pixels, 2, row) {
                POINTER => markers.push(lane),
                [0, 0, 0, 0, 0, 0, 0, 0] => {}
                _ => return Self::default(),
            }
        }
        if let [marker] = markers[..] {
            result.selection = Some(marker);
        }
        if let [comet] = comets[..] {
            result.comet = Some(comet);
        }
        let boundaries: Vec<_> = gates
            .iter()
            .enumerate()
            .filter(|(_, votes)| **votes >= 2)
            .map(|(x, _)| x)
            .collect();
        if let [entry, _exit] = boundaries[..] {
            result.gate = Some(entry);
        }
        result.complete = tile(pixels, 9, 5) == THREE
            && tile(pixels, 10, 5) == ZERO
            && tile(pixels, 12, 5) == THREE
            && tile(pixels, 13, 5) == ZERO;
        result
    }

    pub(super) fn view(&self) -> Value {
        json!({"selected_lane":self.selection,"comet":self.comet.map(|(lane,column)|json!({"lane":lane,"column":column})),
            "gate_column":self.gate,"score_matches_target":self.complete})
    }

    pub(super) fn input(&self) -> u8 {
        let (Some(player), Some((lane, x)), Some(gate)) = (self.selection, self.comet, self.gate)
        else {
            return 0;
        };
        if player < lane {
            4
        } else if player > lane {
            8
        } else if x >= gate {
            128
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(frame: &mut [u8], col: usize, row: usize, mask: [u8; 8]) {
        for (y, bits) in mask.into_iter().enumerate() {
            for x in 0..8 {
                let i = ((8 * row + y) * 256 + 8 * col + x) * 3;
                frame[i..i + 3].fill(if bits & (128 >> x) != 0 { 255 } else { 0 });
            }
        }
    }

    #[test]
    fn partial_or_ambiguous_art_cannot_steer_or_claim_a_score() {
        let mut frame = vec![0; 256 * 240 * 3];
        for row in [8, 11, 14] {
            for x in 0..22 {
                paint(
                    &mut frame,
                    x + 4,
                    row,
                    if matches!(x, 14 | 21) { GATE } else { RAIL },
                );
            }
        }
        paint(&mut frame, 2, 8, POINTER);
        paint(&mut frame, 6, 11, COMET);
        for (col, digit) in [(9, THREE), (10, ZERO), (12, THREE), (13, ZERO)] {
            paint(&mut frame, col, 5, digit);
        }
        let lanes = Lanes::read(&frame);
        assert_eq!(lanes.input(), 4);
        assert!(lanes.complete);
        for (col, mask) in [(18, RAIL), (25, RAIL), (9, GATE)] {
            let mut damaged = frame.clone();
            for row in [8, 11, 14] {
                paint(&mut damaged, col, row, mask);
            }
            let lanes = Lanes::read(&damaged);
            assert_eq!(lanes.gate, None);
            assert_eq!(lanes.input(), 0);
        }
        let mut damaged = frame.clone();
        paint(&mut damaged, 2, 8, GATE);
        assert_eq!(Lanes::read(&damaged).selection, None);
        for col in [9, 10, 12, 13] {
            paint(&mut frame, col, 5, POINTER);
        }
        assert!(!Lanes::read(&frame).complete);
    }
}
