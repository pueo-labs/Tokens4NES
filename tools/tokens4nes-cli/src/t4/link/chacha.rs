//! ChaCha20-Poly1305 (RFC 8439), one block at a time.
//!
//! ChaCha20 works on 32-bit numbers, low byte first. Poly1305 holds its number as 17 single
//! bytes, so that an 8-bit machine can follow every step.

use super::bytes::{Notes, Quiet, Refusal, Secret, same};
use std::hint::black_box;

pub const TAG: usize = 16;

fn words(bytes: &[u8]) -> impl Iterator<Item = u32> {
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|four| u32::from_le_bytes(*four))
}

fn quarter(s: &mut [u32; 16], [a, b, c, d]: [usize; 4]) {
    for (left, right) in [(16, 12), (8, 7)] {
        s[a] = s[a].wrapping_add(s[b]);
        s[d] = (s[d] ^ s[a]).rotate_left(left);
        s[c] = s[c].wrapping_add(s[d]);
        s[b] = (s[b] ^ s[c]).rotate_left(right);
    }
}

/// One block of 64 key stream bytes (RFC 8439, section 2.3).
pub fn block(key: &[u8; 32], counter: u32, nonce: &[u8; 12], notes: &mut impl Notes) -> Secret<64> {
    let mut start = [0u32; 16];
    let constant = words(b"expand 32-byte k");
    let input = constant
        .chain(words(key))
        .chain([counter])
        .chain(words(nonce));
    start
        .iter_mut()
        .zip(input)
        .for_each(|(place, word)| *place = word);
    let bytes = |s: &[u32; 16]| s.iter().flat_map(|word| word.to_le_bytes()).collect();
    notes.note("chacha start", || bytes(&start));
    let mut s = start;
    for _ in 0..10 {
        for column in 0..4 {
            quarter(&mut s, [column, column + 4, column + 8, column + 12]);
        }
        for d in 0..4 {
            quarter(
                &mut s,
                [d, 4 + (d + 1) % 4, 8 + (d + 2) % 4, 12 + (d + 3) % 4],
            );
        }
    }
    notes.note("chacha after 20 rounds", || bytes(&s));
    let out = Secret::with(|out: &mut [u8; 64]| {
        for (four, (s, start)) in out.as_chunks_mut().0.iter_mut().zip(s.iter().zip(&start)) {
            *four = s.wrapping_add(*start).to_le_bytes();
        }
    });
    notes.note("chacha block", || out.open().to_vec());
    start.fill(0);
    s.fill(0);
    black_box((&mut start, &mut s));
    out
}

/// Mix the key stream into `text`. The same call hides and shows.
pub fn stream(key: &[u8; 32], first: u32, nonce: &[u8; 12], text: &mut [u8]) {
    for (counter, piece) in (first..).zip(text.chunks_mut(64)) {
        let pad = block(key, counter, nonce, &mut Quiet);
        piece
            .iter_mut()
            .zip(pad.open())
            .for_each(|(byte, pad)| *byte ^= pad);
    }
}

/// Poly1305 over pieces that are added one after another.
pub struct Poly1305 {
    sum: [u32; 17],
    r: [u32; 16],
    s: [u8; 16],
    part: [u8; 16],
    used: usize,
}

impl Poly1305 {
    pub fn new(key: &[u8; 32]) -> Self {
        let r = std::array::from_fn(|i| {
            u32::from(match i {
                3 | 7 | 11 | 15 => key[i] & 15,
                4 | 8 | 12 => key[i] & 252,
                _ => key[i],
            })
        });
        Self {
            sum: [0; 17],
            r,
            s: std::array::from_fn(|i| key[16 + i]),
            part: [0; 16],
            used: 0,
        }
    }

    /// sum = (sum + the next 16 bytes with a 1 above them) * r, modulo 2^130 - 5.
    fn step(&mut self) {
        for (place, byte) in self.sum.iter_mut().zip(&self.part[..self.used]) {
            *place += u32::from(*byte);
        }
        self.sum[self.used] += 1;
        self.used = 0;
        let (sum, r) = (&self.sum, &self.r);
        // 2^136 is worth 320.
        let mut product: [u32; 17] = std::array::from_fn(|i| {
            let low: u32 = (0..=i.min(15)).map(|j| r[j] * sum[i - j]).sum();
            let high: u32 = (i + 1..16).map(|j| r[j] * sum[i + 17 - j]).sum();
            low + 320 * high
        });
        // Bits from 130 up come back times 5.
        for _ in 0..2 {
            let mut over = 0;
            for place in &mut product {
                over += *place;
                *place = over & 255;
                over >>= 8;
            }
            over = (over << 6) | (product[16] >> 2);
            product[16] &= 3;
            product[0] += 5 * over;
        }
        self.sum = product;
    }

    pub fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.part[self.used] = *byte;
            self.used += 1;
            if self.used == 16 {
                self.step();
            }
        }
    }

    /// Zeros up to a multiple of 16, as the AEAD wants after each part.
    fn fill_up(&mut self) {
        while self.used != 0 {
            self.add(&[0]);
        }
    }

    pub fn finish(mut self) -> [u8; TAG] {
        if self.used != 0 {
            self.step();
        }
        let add = |sum: &[u32; 17], small: u32| {
            let mut over = small;
            sum.map(|place| {
                over += place;
                let low = over & 255;
                over >>= 8;
                low
            })
        };
        let sum = add(&self.sum, 0);
        // Adding 5 reaches bit 130 exactly when the sum is not below 2^130 - 5.
        let less = add(&sum, 5);
        let keep_less = black_box((less[16] >> 2).wrapping_neg());
        let mut over = 0;
        std::array::from_fn(|i| {
            over += ((less[i] & keep_less) | (sum[i] & !keep_less)) + u32::from(self.s[i]);
            let low = over as u8;
            over >>= 8;
            low
        })
    }
}

impl Drop for Poly1305 {
    fn drop(&mut self) {
        self.sum.fill(0);
        self.r.fill(0);
        self.s.fill(0);
        self.part.fill(0);
        black_box(self);
    }
}

/// One message being sealed or opened, a few blocks at a time, so that a slow machine can keep
/// its screen alive. 1 KB takes a stock C64 seconds.
///
/// When opening, the tag is checked over the whole message before the first byte is shown.
pub struct Job {
    key: Secret<32>,
    nonce: [u8; 12],
    poly: Option<Poly1305>,
    aad: usize,
    text: Vec<u8>,
    /// Where the next block of hiding or showing starts, and of adding to the tag.
    hidden: usize,
    added: usize,
    /// The tag that came with the message. None when sealing.
    given: Option<[u8; TAG]>,
    /// The tag that was found.
    tag: Option<[u8; TAG]>,
}

impl Job {
    fn new(
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        text: Vec<u8>,
        given: Option<[u8; TAG]>,
    ) -> Self {
        let pad = block(key, 0, nonce, &mut Quiet);
        let mut poly = Poly1305::new(pad.open()[..32].try_into().expect("32 bytes"));
        poly.add(aad);
        poly.fill_up();
        Self {
            key: Secret::new(*key),
            nonce: *nonce,
            poly: Some(poly),
            aad: aad.len(),
            text,
            hidden: 0,
            added: 0,
            given,
            tag: None,
        }
    }

    /// A pair of key and nonce may be used for one message, ever.
    pub fn seal(key: &[u8; 32], nonce: &[u8; 12], aad: &[u8], text: Vec<u8>) -> Self {
        Self::new(key, nonce, aad, text, None)
    }

    pub fn open(
        key: &[u8; 32],
        nonce: &[u8; 12],
        aad: &[u8],
        hidden: Vec<u8>,
        tag: [u8; TAG],
    ) -> Self {
        Self::new(key, nonce, aad, hidden, Some(tag))
    }

    fn cipher(&mut self) {
        let to = self.text.len().min(self.hidden + 64);
        let counter = (self.hidden / 64 + 1) as u32;
        stream(
            self.key.open(),
            counter,
            &self.nonce,
            &mut self.text[self.hidden..to],
        );
        self.hidden = to;
    }

    fn authenticate(&mut self) {
        let Some(poly) = &mut self.poly else {
            return;
        };
        let to = self.text.len().min(self.added + 64);
        poly.add(&self.text[self.added..to]);
        self.added = to;
        if to == self.text.len() {
            poly.fill_up();
            poly.add(&(self.aad as u64).to_le_bytes());
            poly.add(&(to as u64).to_le_bytes());
            self.tag = self.poly.take().map(Poly1305::finish);
        }
    }

    /// Do one block of 64 bytes, in one direction. True when the message is finished.
    pub fn step(&mut self) -> Result<bool, Refusal> {
        let all = self.text.len();
        match (self.given, self.tag) {
            (None, None) => {
                self.cipher();
                self.authenticate();
            }
            (None, Some(_)) => {}
            (Some(_), None) => self.authenticate(),
            (Some(given), Some(found)) if !same(&given, &found) => {
                super::bytes::wipe(&mut self.text);
                return Err(Refusal::NotGenuine);
            }
            (Some(_), Some(_)) => self.cipher(),
        }
        Ok(self.tag.is_some() && self.hidden == all && (self.given.is_none() || self.checked()))
    }

    /// What is in memory now, for a test of what shows too early.
    #[cfg(test)]
    pub fn held(&self) -> &[u8] {
        &self.text
    }

    fn checked(&self) -> bool {
        matches!((&self.given, &self.tag), (Some(given), Some(found)) if same(given, found))
    }

    /// The message and its tag. A message that is not finished, or not genuine, is refused.
    pub fn finish(mut self) -> Result<(Vec<u8>, [u8; TAG]), Refusal> {
        while !self.step()? {}
        let tag = self.tag.expect("a finished message has a tag");
        Ok((std::mem::take(&mut self.text), tag))
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        super::bytes::wipe(&mut self.text);
    }
}
