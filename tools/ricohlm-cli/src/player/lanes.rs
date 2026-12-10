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
        for rgb in pixels[start..start + 24].chunks_exact(3) {
            *line = (*line << 1) | u8::from(rgb != &pixels[..3]);
        }
    }
    mask
}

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
                let height = mask.iter().filter(|&&line| line != 0).count();
                let width = mask.iter().fold(0, |union, line| union | line).count_ones();
                match (width, height) {
                    (3.., 1..=2) => rails += 1,
                    (1..=2, 4..) => {
                        rails += 1;
                        *gate_votes += 1;
                    }
                    (3.., 3..) => comets.push((lane, x)),
                    _ => {}
                }
            }
            if rails < 19 {
                return Self::default();
            }
            if tile(pixels, 2, row) != [0; 8] {
                markers.push(lane);
            }
        }
        if let [marker] = markers[..] {
            result.selection = Some(marker);
        }
        if let [comet] = comets[..] {
            result.comet = Some(comet);
        }
        result.gate = gates.iter().position(|&votes| votes >= 2);
        let tens = tile(pixels, 9, 5);
        let ones = tile(pixels, 10, 5);
        result.complete = tens != [0; 8]
            && ones != [0; 8]
            && tens == tile(pixels, 12, 5)
            && ones == tile(pixels, 13, 5);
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
