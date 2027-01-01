//! SHA-3 and SHAKE (FIPS 202, final), for whole bytes.
//!
//! The state is 200 bytes: 25 lanes of 8 bytes, low byte first. Input is mixed straight into
//! the state, so there is no block buffer. That is how small machines should do it too.

use super::bytes::{Notes, Quiet};
use std::hint::black_box;

const ROUNDS: [u64; 24] = [
    0x0000000000000001,
    0x0000000000008082,
    0x800000000000808a,
    0x8000000080008000,
    0x000000000000808b,
    0x0000000080000001,
    0x8000000080008081,
    0x8000000000008009,
    0x000000000000008a,
    0x0000000000000088,
    0x0000000080008009,
    0x000000008000000a,
    0x000000008000808b,
    0x800000000000008b,
    0x8000000000008089,
    0x8000000000008003,
    0x8000000000008002,
    0x8000000000000080,
    0x000000000000800a,
    0x800000008000000a,
    0x8000000080008081,
    0x8000000000008080,
    0x0000000080000001,
    0x8000000080008008,
];

/// Following one lane through rho and pi: where it goes next, and how far it turns.
const WALK: [(usize, u32); 24] = [
    (10, 1),
    (7, 3),
    (11, 6),
    (17, 10),
    (18, 15),
    (3, 21),
    (5, 28),
    (16, 36),
    (8, 45),
    (21, 55),
    (24, 2),
    (4, 14),
    (15, 27),
    (23, 41),
    (19, 56),
    (13, 8),
    (12, 25),
    (2, 43),
    (20, 62),
    (14, 18),
    (22, 39),
    (9, 61),
    (6, 20),
    (1, 44),
];

type Lanes = [u64; 25];

/// The 24 rounds. Every round touches every lane, and nothing depends on the contents.
pub fn permute(a: &mut Lanes, notes: &mut impl Notes) {
    for (round, constant) in ROUNDS.iter().enumerate() {
        // theta
        let column: [u64; 5] = std::array::from_fn(|x| (0..5).fold(0, |c, y| c ^ a[x + 5 * y]));
        for (at, lane) in a.iter_mut().enumerate() {
            *lane ^= column[(at + 4) % 5] ^ column[(at + 1) % 5].rotate_left(1);
        }
        // rho and pi
        let mut carried = a[1];
        for (to, turn) in WALK {
            carried = std::mem::replace(&mut a[to], carried.rotate_left(turn));
        }
        // chi
        for row in a.as_chunks_mut::<5>().0 {
            let old = *row;
            for x in 0..5 {
                row[x] = old[x] ^ (!old[(x + 1) % 5] & old[(x + 2) % 5]);
            }
        }
        // iota
        a[0] ^= constant;
        notes.note(&format!("round {round:02}"), || {
            a.iter().flat_map(|lane| lane.to_le_bytes()).collect()
        });
    }
}

/// One running hash. `rate` is how many bytes fit before the state is stirred.
pub struct Sponge {
    lanes: Lanes,
    rate: usize,
    at: usize,
    end: u8,
}

impl Sponge {
    fn new(rate: usize, end: u8) -> Self {
        Self {
            lanes: [0; 25],
            rate,
            at: 0,
            end,
        }
    }
    pub fn sha3_256() -> Self {
        Self::new(136, 0x06)
    }
    pub fn sha3_512() -> Self {
        Self::new(72, 0x06)
    }
    pub fn shake128() -> Self {
        Self::new(168, 0x1f)
    }
    pub fn shake256() -> Self {
        Self::new(136, 0x1f)
    }

    fn mix(&mut self, at: usize, byte: u8) {
        self.lanes[at / 8] ^= u64::from(byte) << (8 * (at % 8));
    }

    pub fn absorb(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.mix(self.at, *byte);
            self.at += 1;
            if self.at == self.rate {
                permute(&mut self.lanes, &mut Quiet);
                self.at = 0;
            }
        }
    }

    /// End the input. What comes back gives output.
    pub fn finish(mut self) -> Output {
        self.mix(self.at, self.end);
        self.mix(self.rate - 1, 0x80);
        self.at = self.rate;
        Output(self)
    }
}

impl Drop for Sponge {
    fn drop(&mut self) {
        self.lanes = [0; 25];
        black_box(&mut self.lanes);
    }
}

/// A hash that has all its input and can be read, a few bytes at a time.
pub struct Output(Sponge);

impl Output {
    pub fn read(&mut self, out: &mut [u8]) {
        let Self(sponge) = self;
        for byte in out {
            if sponge.at == sponge.rate {
                permute(&mut sponge.lanes, &mut Quiet);
                sponge.at = 0;
            }
            *byte = sponge.lanes[sponge.at / 8].to_le_bytes()[sponge.at % 8];
            sponge.at += 1;
        }
    }
}

fn run(mut sponge: Sponge, parts: &[&[u8]], out: &mut [u8]) {
    parts.iter().for_each(|part| sponge.absorb(part));
    sponge.finish().read(out);
}

pub fn sha3_256(parts: &[&[u8]]) -> [u8; 32] {
    let mut out = [0; 32];
    run(Sponge::sha3_256(), parts, &mut out);
    out
}

pub fn sha3_512(parts: &[&[u8]], out: &mut [u8; 64]) {
    run(Sponge::sha3_512(), parts, out);
}

pub fn shake256(parts: &[&[u8]], out: &mut [u8]) {
    run(Sponge::shake256(), parts, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_round_constants_come_from_the_shift_register_in_fips_202() {
        let mut register = 1u8;
        for constant in ROUNDS {
            let mut want = 0u64;
            for j in 0..7 {
                want |= u64::from(register & 1) << ((1 << j) - 1);
                register = (register << 1) ^ (0x71 & (register >> 7).wrapping_neg());
            }
            assert_eq!(constant, want);
        }
    }

    #[test]
    fn the_walk_is_the_one_in_fips_202() {
        let (mut x, mut y) = (1, 0);
        for (t, (to, turn)) in WALK.into_iter().enumerate() {
            (x, y) = (y, (2 * x + 3 * y) % 5);
            assert_eq!((to, turn as usize), (x + 5 * y, (t + 1) * (t + 2) / 2 % 64));
        }
    }

    #[test]
    fn pieces_give_the_same_hash_as_the_whole() {
        let data: Vec<u8> = (0..500).map(|i| (i * 7) as u8).collect();
        for length in [0, 1, 71, 72, 135, 136, 137, 168, 272, 500] {
            let whole = sha3_256(&[&data[..length]]);
            for cut in [0, length / 3, length] {
                assert_eq!(sha3_256(&[&data[..cut], &data[cut..length]]), whole);
            }
        }
        let (mut once, mut pieces) = ([0; 400], [0; 400]);
        shake256(&[&data], &mut once);
        let mut sponge = Sponge::shake256();
        sponge.absorb(&data);
        let mut output = sponge.finish();
        pieces.chunks_mut(7).for_each(|piece| output.read(piece));
        assert_eq!(once, pieces);
    }
}
