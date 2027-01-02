//! X25519 (RFC 7748), with numbers held as 32 single bytes.
//!
//! Bytes are slow here and natural on an 8-bit machine: every step of a multiplication can be
//! compared. A number is below 2^256 and may be above the prime until [`finish`].
//! The work is the same for every key: no branch and no table index depends on a secret.

use super::bytes::{Notes, Quiet, Refusal, Secret, same};
use std::hint::black_box;

/// 32 places of 8 bits, low place first. Places hold more than 8 bits only inside a step.
type Number = [u32; 32];

pub const BASE: [u8; 32] = {
    let mut base = [0; 32];
    base[0] = 9;
    base
};

/// Bring every place back to 8 bits. What leaves at the top comes back times 38,
/// because 2^256 is 38 more than a multiple of the prime. Three passes are always enough.
fn carry(n: &mut Number) {
    for _ in 0..3 {
        let mut over = 0;
        for place in n.iter_mut() {
            over += *place;
            *place = over & 255;
            over >>= 8;
        }
        n[0] += 38 * over;
    }
}

fn add(a: &Number, b: &Number) -> Number {
    let mut sum = std::array::from_fn(|i| a[i] + b[i]);
    carry(&mut sum);
    sum
}

/// Four times the prime is added first, spread so that no place goes below zero.
fn subtract(a: &Number, b: &Number) -> Number {
    let mut rest = std::array::from_fn(|i| a[i] + if i == 0 { 436 } else { 510 } - b[i]);
    carry(&mut rest);
    rest
}

fn multiply(a: &Number, b: &Number) -> Number {
    let mut product = std::array::from_fn(|i| {
        let low: u32 = (0..=i).map(|j| a[j] * b[i - j]).sum();
        let high: u32 = (i + 1..32).map(|j| a[j] * b[i + 32 - j]).sum();
        low + 38 * high
    });
    carry(&mut product);
    product
}

fn square(a: &Number, times: usize) -> Number {
    (0..times).fold(*a, |a, _| multiply(&a, &a))
}

fn times_small(a: &Number, small: u32) -> Number {
    let mut product = a.map(|place| place * small);
    carry(&mut product);
    product
}

/// 1/z, as z to the power p - 2. The steps are fixed.
fn invert(z: &Number) -> Number {
    let z2 = square(z, 1);
    let z9 = multiply(&square(&z2, 2), z);
    let z11 = multiply(&z9, &z2);
    // `ones_n` is z to the power 2^n - 1.
    let ones_5 = multiply(&square(&z11, 1), &z9);
    let ones_10 = multiply(&square(&ones_5, 5), &ones_5);
    let ones_20 = multiply(&square(&ones_10, 10), &ones_10);
    let ones_40 = multiply(&square(&ones_20, 20), &ones_20);
    let ones_50 = multiply(&square(&ones_40, 10), &ones_10);
    let ones_100 = multiply(&square(&ones_50, 50), &ones_50);
    let ones_200 = multiply(&square(&ones_100, 100), &ones_100);
    let ones_250 = multiply(&square(&ones_200, 50), &ones_50);
    multiply(&square(&ones_250, 5), &z11)
}

/// The one true value below the prime, as bytes.
fn finish(n: &Number) -> [u8; 32] {
    let add_19_times = |n: &Number, times: u32| {
        let mut over = 19 * times;
        let sum: Number = std::array::from_fn(|i| {
            over += n[i];
            let place = over & 255;
            over >>= 8;
            place
        });
        sum
    };
    // Bit 255 is worth 19. After this the number is below twice the prime.
    let mut n = *n;
    let top = n[31] >> 7;
    n[31] &= 127;
    n = add_19_times(&n, top);
    // Adding 19 reaches bit 255 exactly when the number is not below the prime.
    let mut less = add_19_times(&n, 1);
    let keep_less = (less[31] >> 7).wrapping_neg();
    less[31] &= 127;
    std::array::from_fn(|i| ((less[i] & keep_less) | (n[i] & !keep_less)) as u8)
}

/// Swap when `swap` is 1, without a branch.
fn exchange(a: &mut Number, b: &mut Number, swap: u32) {
    let mask = black_box(swap.wrapping_neg());
    for (a, b) in a.iter_mut().zip(b) {
        let change = (*a ^ *b) & mask;
        *a ^= change;
        *b ^= change;
    }
}

/// The function X25519(k, u) of RFC 7748, section 5, all-zero results included.
pub fn x25519(key: &[u8; 32], point: &[u8; 32], notes: &mut impl Notes) -> Secret<32> {
    let k = Secret::<32>::with(|k| {
        *k = *key;
        k[0] &= 248;
        k[31] = (k[31] & 127) | 64;
    });
    notes.note("key after clamping", || k.open().to_vec());

    let mut x1: Number = point.map(u32::from);
    x1[31] &= 127;
    let one: Number = std::array::from_fn(|i| u32::from(i == 0));
    let (mut x2, mut z2) = (one, [0; 32]);
    let (mut x3, mut z3) = (x1, one);
    let mut swapped = 0;
    for bit in (0..255).rev() {
        let now = u32::from(k.open()[bit / 8] >> (bit % 8) & 1);
        exchange(&mut x2, &mut x3, swapped ^ now);
        exchange(&mut z2, &mut z3, swapped ^ now);
        swapped = now;

        let a = add(&x2, &z2);
        let b = subtract(&x2, &z2);
        let (aa, bb) = (square(&a, 1), square(&b, 1));
        let e = subtract(&aa, &bb);
        let da = multiply(&subtract(&x3, &z3), &a);
        let cb = multiply(&add(&x3, &z3), &b);
        x3 = square(&add(&da, &cb), 1);
        z3 = multiply(&x1, &square(&subtract(&da, &cb), 1));
        x2 = multiply(&aa, &bb);
        z2 = multiply(&e, &add(&aa, &times_small(&e, 121_665)));
        if bit >= 252 || bit == 0 {
            for (name, n) in [("x2", &x2), ("z2", &z2), ("x3", &x3), ("z3", &z3)] {
                notes.note(&format!("bit {bit} {name}"), || finish(n).to_vec());
            }
        }
    }
    exchange(&mut x2, &mut x3, swapped);
    exchange(&mut z2, &mut z3, swapped);
    let inverse = invert(&z2);
    notes.note("1/z2", || finish(&inverse).to_vec());
    let out = Secret::new(finish(&multiply(&x2, &inverse)));
    for n in [&mut x2, &mut z2, &mut x3, &mut z3] {
        n.fill(0);
        black_box(n);
    }
    notes.note("result", || out.open().to_vec());
    out
}

pub fn public_key(key: &[u8; 32]) -> [u8; 32] {
    *x25519(key, &BASE, &mut Quiet).open()
}

/// The shared secret, refused when it is all zero (RFC 7748, section 6.1).
pub fn shared(key: &[u8; 32], point: &[u8; 32]) -> Result<Secret<32>, Refusal> {
    let out = x25519(key, point, &mut Quiet);
    if same(out.open(), &[0; 32]) {
        return Err(Refusal::ZeroShared);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(low: u8, rest: u8, high: u8) -> Number {
        std::array::from_fn(|i| match i {
            0 => low.into(),
            31 => high.into(),
            _ => rest.into(),
        })
    }

    #[test]
    fn finishing_gives_the_one_value_below_the_prime() {
        let small =
            |value: u8| -> [u8; 32] { std::array::from_fn(|i| if i == 0 { value } else { 0 }) };
        // p - 1, p, p + 1, 2p - 1, 2p, 2p + 37: the last is the largest 32 bytes can hold.
        let minus_one = finish(&number(0xec, 255, 127));
        assert_eq!((minus_one[0], minus_one[31]), (0xec, 127));
        assert_eq!(finish(&number(0xed, 255, 127)), small(0));
        assert_eq!(finish(&number(0xee, 255, 127)), small(1));
        assert_eq!(finish(&number(0xd9, 255, 255)), minus_one);
        assert_eq!(finish(&number(0xda, 255, 255)), small(0));
        assert_eq!(finish(&number(0xff, 255, 255)), small(37));
    }

    #[test]
    fn sums_and_products_hold_at_the_edges() {
        let edges = [
            number(0, 0, 0),
            number(1, 0, 0),
            number(0xec, 255, 127),
            number(0xed, 255, 127),
            number(0xda, 255, 255),
            number(0xff, 255, 255),
            number(3, 200, 99),
        ];
        for a in &edges {
            for b in &edges {
                assert_eq!(finish(&add(&subtract(a, b), b)), finish(a));
                assert_eq!(finish(&multiply(a, b)), finish(&multiply(b, a)));
                let twice = add(b, b);
                let sum = add(&multiply(a, b), &multiply(a, b));
                assert_eq!(finish(&multiply(a, &twice)), finish(&sum));
                for n in [
                    add(a, b),
                    subtract(a, b),
                    multiply(a, b),
                    times_small(a, 121_665),
                ] {
                    assert!(n.iter().all(|place| *place < 256));
                }
            }
            if finish(a) != [0; 32] {
                assert_eq!(finish(&multiply(a, &invert(a))), finish(&number(1, 0, 0)));
            }
        }
    }
}
