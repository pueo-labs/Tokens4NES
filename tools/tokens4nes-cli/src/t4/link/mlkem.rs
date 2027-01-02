//! ML-KEM-512 and ML-KEM-768 (FIPS 203, final), from the seed form of the private key.
//!
//! Numbers modulo 3329 are always kept between 0 and 3328, two bytes each. The matrix is made
//! one entry at a time and never stored. No branch, table index or division depends on a secret.
//! Rejection sampling does branch, but only on the public matrix.

use super::bytes::{Notes, Quiet, Refusal, Secret, difference, same};
use super::keccak::{Sponge, sha3_256, sha3_512, shake256};
use std::hint::black_box;

pub const Q: u32 = 3329;
const N: usize = 256;

/// One of the sizes of ML-KEM.
#[derive(Debug, PartialEq, Eq)]
pub struct Size {
    pub name: &'static str,
    k: usize,
    eta1: usize,
    du: u32,
    dv: u32,
}

pub const ML_KEM_512: Size = Size {
    name: "ML-KEM-512",
    k: 2,
    eta1: 3,
    du: 10,
    dv: 4,
};

pub const ML_KEM_768: Size = Size {
    name: "ML-KEM-768",
    k: 3,
    eta1: 2,
    du: 10,
    dv: 4,
};

impl Size {
    pub const fn public_key(&self) -> usize {
        384 * self.k + 32
    }
    pub const fn private_key(&self) -> usize {
        768 * self.k + 96
    }
    pub const fn ciphertext(&self) -> usize {
        32 * (self.du as usize * self.k + self.dv as usize)
    }
}

/// `n / 3329` for every `n` up to 41 million, which is more than any sum here.
/// A multiplication, because the time of a division can depend on the number.
const fn divide(n: u32) -> u32 {
    ((n as u64 * 20_642_679) >> 36) as u32
}

const fn modulo(n: u32) -> u16 {
    (n - Q * divide(n)) as u16
}

/// 17 to the power of the 7 bits of `i` in reverse order.
const ZETAS: [u16; 128] = {
    let mut table = [0; 128];
    let mut i = 0;
    while i < 128 {
        let mut power = (i as u8).reverse_bits() >> 1;
        let mut value = 1;
        while power > 0 {
            value = value * 17 % Q;
            power -= 1;
        }
        table[i] = value as u16;
        i += 1;
    }
    table
};

/// 256 numbers modulo 3329. Wiped when dropped, because most of them are secret.
struct Poly([u16; N]);

impl Poly {
    fn zero() -> Self {
        Self([0; N])
    }

    fn bytes(&self) -> Vec<u8> {
        self.0.iter().flat_map(|c| c.to_le_bytes()).collect()
    }

    fn add(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a = modulo(u32::from(*a) + u32::from(*b));
        }
    }

    fn subtract_from(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(&other.0) {
            *a = modulo(u32::from(*b) + Q - u32::from(*a));
        }
    }

    /// Algorithm 9.
    fn ntt(&mut self) {
        let mut zetas = ZETAS[1..].iter();
        for length in [128, 64, 32, 16, 8, 4, 2] {
            for piece in self.0.chunks_mut(2 * length) {
                let zeta = u32::from(*zetas.next().expect("127 pieces"));
                let (low, high) = piece.split_at_mut(length);
                for (a, b) in low.iter_mut().zip(high) {
                    let t = u32::from(modulo(zeta * u32::from(*b)));
                    *b = modulo(u32::from(*a) + Q - t);
                    *a = modulo(u32::from(*a) + t);
                }
            }
        }
    }

    /// Algorithm 10.
    fn inverse_ntt(&mut self) {
        let mut zetas = ZETAS[1..].iter().rev();
        for length in [2, 4, 8, 16, 32, 64, 128] {
            // The pieces run forward and the table runs backward.
            for piece in self.0.chunks_mut(2 * length) {
                let zeta = u32::from(*zetas.next().expect("127 pieces"));
                let (low, high) = piece.split_at_mut(length);
                for (a, b) in low.iter_mut().zip(high) {
                    let (old, new) = (u32::from(*a), u32::from(*b));
                    *a = modulo(old + new);
                    *b = modulo(zeta * (new + Q - old));
                }
            }
        }
        // 3303 is 1/128.
        self.0
            .iter_mut()
            .for_each(|c| *c = modulo(u32::from(*c) * 3303));
    }

    /// Algorithms 11 and 12: add a * b, all in the NTT domain.
    fn add_product(&mut self, a: &Self, b: &Self) {
        let pairs = self.0.as_chunks_mut::<2>().0.iter_mut();
        let inputs = a.0.as_chunks::<2>().0.iter().zip(b.0.as_chunks::<2>().0);
        for (i, (out, (a, b))) in pairs.zip(inputs).enumerate() {
            let zeta = u32::from(ZETAS[64 + i / 2]);
            let gamma = if i % 2 == 0 { zeta } else { Q - zeta };
            let [a0, a1] = a.map(u32::from);
            let [b0, b1] = b.map(u32::from);
            let high = u32::from(modulo(a1 * b1));
            out[0] = modulo(u32::from(out[0]) + a0 * b0 + high * gamma);
            out[1] = modulo(u32::from(out[1]) + a0 * b1 + a1 * b0);
        }
    }

    /// Algorithm 7: entry (row, column) of the public matrix.
    fn matrix(rho: &[u8], row: usize, column: usize) -> Self {
        let mut sponge = Sponge::shake128();
        sponge.absorb(rho);
        sponge.absorb(&[column as u8, row as u8]);
        let mut output = sponge.finish();
        let mut poly = Self::zero();
        let mut filled = 0;
        while filled < N {
            let mut three = [0; 3];
            output.read(&mut three);
            let [a, b, c] = three.map(u16::from);
            for candidate in [a | (b & 15) << 8, b >> 4 | c << 4] {
                if u32::from(candidate) < Q && filled < N {
                    poly.0[filled] = candidate;
                    filled += 1;
                }
            }
        }
        poly
    }

    /// Algorithm 8 on SHAKE256 output: small numbers, as the difference of two counts of bits.
    fn noise(seed: &[u8; 32], number: u8, eta: usize) -> Self {
        let mut sponge = Sponge::shake256();
        sponge.absorb(seed);
        sponge.absorb(&[number]);
        let mut output = sponge.finish();
        let mut poly = Self::zero();
        // 4 numbers take 8 * eta bits, a whole number of bytes.
        for four in poly.0.chunks_mut(4) {
            let mut bytes = [0; 4];
            output.read(&mut bytes[..eta]);
            let mut bits = u32::from_le_bytes(bytes);
            for c in four {
                let mut count = Q;
                for i in 0..2 * eta {
                    let bit = bits & 1;
                    bits >>= 1;
                    count = if i < eta { count + bit } else { count - bit };
                }
                *c = modulo(count);
            }
        }
        poly
    }

    /// Algorithm 5: the low `width` bits of each number, packed from the lowest bit up.
    fn pack(&self, width: u32, out: &mut [u8]) {
        let (mut held, mut bits) = (0u32, 0);
        let mut out = out.iter_mut();
        for c in self.0 {
            held |= u32::from(c) << bits;
            bits += width;
            while bits >= 8 {
                *out.next().expect("32 bytes for each bit") = held as u8;
                held >>= 8;
                bits -= 8;
            }
        }
    }

    /// Algorithm 6, without the reduction. The caller checks or knows the range.
    fn unpack(width: u32, bytes: &[u8]) -> Self {
        let (mut held, mut bits) = (0u32, 0);
        let mut bytes = bytes.iter();
        let mut poly = Self::zero();
        for c in &mut poly.0 {
            while bits < width {
                held |= u32::from(*bytes.next().expect("32 bytes for each bit")) << bits;
                bits += 8;
            }
            *c = (held & ((1 << width) - 1)) as u16;
            held >>= width;
            bits -= width;
        }
        poly
    }

    fn compress(&mut self, width: u32) {
        for c in &mut self.0 {
            *c = compress(*c, width);
        }
    }

    fn decompress(&mut self, width: u32) {
        for c in &mut self.0 {
            *c = decompress(*c, width);
        }
    }
}

impl Drop for Poly {
    fn drop(&mut self) {
        self.0.fill(0);
        black_box(&mut self.0);
    }
}

/// Formula 4.7: the nearest of 2^width steps.
const fn compress(c: u16, width: u32) -> u16 {
    (divide(((c as u32) << width) + Q / 2) & ((1 << width) - 1)) as u16
}

/// Formula 4.8.
const fn decompress(c: u16, width: u32) -> u16 {
    ((c as u32 * Q + (1 << (width - 1))) >> width) as u16
}

/// Both keys, from the two secret seeds `d` and `z` (Algorithms 13 and 16).
/// The private key is the long form of FIPS 203. Keep the 64 byte seed instead where space is short.
pub fn key_pair(
    size: &Size,
    d: &[u8; 32],
    z: &[u8; 32],
    notes: &mut impl Notes,
) -> (Vec<u8>, PrivateKey) {
    let k = size.k;
    let seeds = Secret::with(|out| sha3_512(&[d, &[k as u8]], out));
    let (rho, sigma) = halves(&seeds);
    notes.note("rho", || rho.to_vec());
    notes.note("sigma", || sigma.to_vec());
    let noise = |number: usize| Poly::noise(sigma, number as u8, size.eta1);

    let mut private = vec![0; size.private_key()];
    let mut public = vec![0; size.public_key()];
    let secret: Vec<Poly> = (0..k)
        .map(|i| {
            let mut s = noise(i);
            notes.note(&format!("s[{i}]"), || s.bytes());
            s.ntt();
            notes.note(&format!("s[{i}] in the NTT domain"), || s.bytes());
            s.pack(12, &mut private[384 * i..][..384]);
            s
        })
        .collect();
    for row in 0..k {
        let mut t = noise(k + row);
        notes.note(&format!("e[{row}]"), || t.bytes());
        t.ntt();
        for (column, s) in secret.iter().enumerate() {
            let a = Poly::matrix(rho, row, column);
            notes.note(&format!("A[{row}][{column}]"), || a.bytes());
            t.add_product(&a, s);
        }
        notes.note(&format!("t[{row}] in the NTT domain"), || t.bytes());
        t.pack(12, &mut public[384 * row..][..384]);
    }
    public[384 * k..].copy_from_slice(rho);

    let hash = sha3_256(&[&public]);
    notes.note("H(public key)", || hash.to_vec());
    let mut at = 384 * k;
    for part in [&public[..], &hash, z] {
        private[at..][..part.len()].copy_from_slice(part);
        at += part.len();
    }
    (public, PrivateKey(private))
}

/// The long form of a private key, wiped when dropped.
pub struct PrivateKey(pub Vec<u8>);

impl Drop for PrivateKey {
    fn drop(&mut self) {
        super::bytes::wipe(&mut self.0);
    }
}

fn halves(both: &Secret<64>) -> (&[u8; 32], &[u8; 32]) {
    let (a, b) = both.open().split_at(32);
    (
        a.try_into().expect("32 bytes"),
        b.try_into().expect("32 bytes"),
    )
}

/// Algorithm 14. The ciphertext is handed out in pieces, so nobody has to hold all of it.
fn encrypt(
    size: &Size,
    public: &[u8],
    m: &[u8; 32],
    r: &[u8; 32],
    notes: &mut impl Notes,
    mut out: impl FnMut(&[u8]),
) {
    let k = size.k;
    let rho = &public[384 * k..];
    let y: Vec<Poly> = (0..k)
        .map(|i| {
            let mut y = Poly::noise(r, i as u8, size.eta1);
            notes.note(&format!("y[{i}]"), || y.bytes());
            y.ntt();
            y
        })
        .collect();
    let mut packed = [0; 32 * 12];
    for column in 0..k {
        let mut u = Poly::zero();
        for (row, y) in y.iter().enumerate() {
            u.add_product(&Poly::matrix(rho, row, column), y);
        }
        u.inverse_ntt();
        u.add(&Poly::noise(r, (k + column) as u8, 2));
        notes.note(&format!("u[{column}]"), || u.bytes());
        u.compress(size.du);
        let packed = &mut packed[..32 * size.du as usize];
        u.pack(size.du, packed);
        out(packed);
    }
    let mut v = Poly::zero();
    for (t, y) in public.chunks(384).zip(&y) {
        v.add_product(&Poly::unpack(12, t), y);
    }
    v.inverse_ntt();
    v.add(&Poly::noise(r, 2 * k as u8, 2));
    let mut message = Poly::unpack(1, m);
    message.decompress(1);
    v.add(&message);
    notes.note("v", || v.bytes());
    v.compress(size.dv);
    let packed = &mut packed[..32 * size.dv as usize];
    v.pack(size.dv, packed);
    out(packed);
}

/// The check of section 7.2: the right length, and every number below 3329.
pub fn check_public_key(size: &Size, public: &[u8]) -> Result<(), Refusal> {
    let numbers = public.len() == size.public_key()
        && public[..384 * size.k]
            .chunks(384)
            .all(|piece| Poly::unpack(12, piece).0.iter().all(|c| u32::from(*c) < Q));
    numbers.then_some(()).ok_or(Refusal::BadKey)
}

/// The check of section 7.3 on a long private key from outside.
pub fn check_private_key(size: &Size, private: &[u8]) -> Result<(), Refusal> {
    let good = private.len() == size.private_key() && {
        let (public, rest) = private[384 * size.k..].split_at(size.public_key());
        same(&sha3_256(&[public]), &rest[..32])
    };
    good.then_some(()).ok_or(Refusal::BadKey)
}

/// A shared secret and the ciphertext that carries it, from 32 secret random bytes `m`
/// (Algorithms 17 and 20).
pub fn encapsulate(
    size: &Size,
    public: &[u8],
    m: &[u8; 32],
    notes: &mut impl Notes,
) -> Result<(Secret<32>, Vec<u8>), Refusal> {
    check_public_key(size, public)?;
    let both = Secret::with(|out| sha3_512(&[m, &sha3_256(&[public])], out));
    let (shared, r) = halves(&both);
    notes.note("r", || r.to_vec());
    let mut ciphertext = Vec::with_capacity(size.ciphertext());
    encrypt(size, public, m, r, notes, |piece| {
        ciphertext.extend_from_slice(piece)
    });
    notes.note("shared secret", || shared.to_vec());
    Ok((Secret::new(*shared), ciphertext))
}

/// The shared secret of a ciphertext (Algorithms 18 and 21). A changed ciphertext gives a
/// secret nobody else has, and no sign that anything was wrong.
pub fn decapsulate(
    size: &Size,
    private: &[u8],
    ciphertext: &[u8],
    notes: &mut impl Notes,
) -> Result<Secret<32>, Refusal> {
    if private.len() != size.private_key() || ciphertext.len() != size.ciphertext() {
        return Err(Refusal::Shape);
    }
    let k = size.k;
    let (secret, rest) = private.split_at(384 * k);
    let (public, rest) = rest.split_at(size.public_key());
    let (hash, z) = rest.split_at(32);

    // Algorithm 15: v - s * u.
    let mut w = Poly::zero();
    let (u, v) = ciphertext.split_at(32 * size.du as usize * k);
    for (u, s) in u.chunks(32 * size.du as usize).zip(secret.chunks(384)) {
        let mut u = Poly::unpack(size.du, u);
        u.decompress(size.du);
        u.ntt();
        w.add_product(&Poly::unpack(12, s), &u);
    }
    w.inverse_ntt();
    let mut v = Poly::unpack(size.dv, v);
    v.decompress(size.dv);
    w.subtract_from(&v);
    notes.note("w", || w.bytes());
    w.compress(1);
    let m = Secret::<32>::with(|m| w.pack(1, m));
    notes.note("m again", || m.open().to_vec());

    let both = Secret::with(|out| sha3_512(&[m.open(), hash], out));
    let (good, r) = halves(&both);
    let refused = Secret::<32>::with(|out| shake256(&[z, ciphertext], out));
    notes.note("secret for a refused ciphertext", || {
        refused.open().to_vec()
    });
    let (mut at, mut different) = (0, 0);
    encrypt(size, public, m.open(), r, &mut Quiet, |piece| {
        different |= difference(piece, &ciphertext[at..][..piece.len()]);
        at += piece.len();
    });
    // All ones when anything differed, without a branch.
    let refuse = (black_box(u32::from(different)).wrapping_neg() >> 8) as u8;
    let shared = Secret::with(|out| {
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = (good[i] & !refuse) | (refused.open()[i] & refuse);
        }
    });
    notes.note("shared secret", || shared.open().to_vec());
    Ok(shared)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dividing_by_multiplying_is_exact_where_it_is_used() {
        // The largest sum is in `add_product`: one number and two products.
        let most = 3328 + 2 * 3328 * 3328;
        for n in (0..=most)
            .step_by(7)
            .chain(0..100_000)
            .chain(most - 100_000..=most)
        {
            assert_eq!(divide(n), n / Q, "{n}");
        }
        for multiple in (0..=most).step_by(Q as usize) {
            assert_eq!(divide(multiple), multiple / Q);
            assert_eq!(divide(multiple + Q - 1), multiple / Q);
        }
    }

    #[test]
    fn compressing_rounds_as_the_standard_says() {
        for width in [1, 4, 10] {
            for c in 0..Q as u16 {
                let steps = 1u64 << width;
                let want = (u64::from(c) * steps * 2 + u64::from(Q)) / (2 * u64::from(Q)) % steps;
                assert_eq!(u64::from(compress(c, width)), want, "{c} {width}");
            }
            for c in 0..1u16 << width {
                assert_eq!(compress(decompress(c, width), width), c);
            }
        }
    }

    #[test]
    fn the_ntt_multiplies_polynomials() {
        let numbers = |step: u32| Poly(std::array::from_fn(|i| ((i as u32 * step + 5) % Q) as u16));
        let (mut a, mut b) = (numbers(1234), numbers(777));
        let mut want = [0i64; N];
        for i in 0..N {
            for j in 0..N {
                let sign = if i + j < N { 1 } else { -1 };
                want[(i + j) % N] += sign * i64::from(a.0[i]) * i64::from(b.0[j]);
            }
        }
        a.ntt();
        b.ntt();
        let mut c = Poly::zero();
        c.add_product(&a, &b);
        c.inverse_ntt();
        for (got, want) in c.0.iter().zip(want) {
            assert_eq!(i64::from(*got), want.rem_euclid(Q.into()));
        }
    }

    #[test]
    fn sizes_are_those_of_table_3() {
        let sizes = |s: &Size| (s.public_key(), s.private_key(), s.ciphertext());
        assert_eq!(sizes(&ML_KEM_512), (800, 1632, 768));
        assert_eq!(sizes(&ML_KEM_768), (1184, 2400, 1088));
    }
}
