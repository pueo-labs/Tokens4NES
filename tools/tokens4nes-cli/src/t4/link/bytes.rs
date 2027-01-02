//! Small shared parts: refusals, secrets that are wiped, comparing, checksums and notes.

use std::fmt;
use std::hint::black_box;

/// Why something was refused. Each has one plain sentence for the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The bytes are too short, too long or not in the format.
    Shape,
    Version,
    /// A letter for a friendship this machine does not have.
    Stranger,
    /// Our own letter came back to us.
    Mirror,
    /// The seal does not open: changed on the way, or another key.
    NotGenuine,
    /// This very letter was opened before.
    Repeat,
    /// A genuine new letter under a number already used: the friend's save went back.
    WentBack,
    /// Genuine, but 32 or more behind. It may be late, a repeat, or a new letter from a save
    /// that went back far. Nothing here can tell these apart.
    TooOld,
    /// Sealed with a secret that a renewal has replaced, or that is not here yet.
    OtherEpoch,
    /// A public key that is not encoded as the standard asks.
    BadKey,
    /// X25519 gave all zero bytes.
    ZeroShared,
    /// Not enough key presses gathered yet.
    NeedPresses(u32),
    /// The key presses look like a stuck or automatic source.
    Stuck,
    /// Test keys outside a test, or real keys inside one.
    TestKey,
    /// The secret may only travel over a cable between the two machines.
    CableOnly,
    /// Every number has been used.
    UsedUp,
    /// The save could not be written and read back.
    Save,
    /// No readable copy of the friendship is left.
    SaveLost,
    /// Made at a distance, and the two codes have not been compared yet.
    CompareFirst,
    /// Nothing was asked, something else is being renewed, or the request is not newer than the
    /// last one. After a save went back that stays so until a letter of the friend has moved
    /// the numbers on.
    NotNow,
    /// The two sides may be one secret apart, so there is no code to compare.
    Renewing,
    /// Another friendship on this machine has the same number.
    Taken,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let text = match self {
            Self::NeedPresses(more) => {
                return write!(f, "Not enough chance gathered. {more} more key presses.");
            }
            Self::Shape => "This is not a whole message.",
            Self::Version => "This message needs a newer version.",
            Self::Stranger => "This letter is for another friendship.",
            Self::Mirror => "This is your own letter, sent back to you.",
            Self::NotGenuine => "This letter was changed, or is not from your friend.",
            Self::Repeat => "You already have this letter.",
            Self::WentBack => {
                "Your friend's save went back. Write to them, then ask them to send it again."
            }
            Self::TooOld => {
                "An old letter, or your friend's save went back. Write to them, then ask."
            }
            Self::OtherEpoch => "This letter uses a secret that is not in this save.",
            Self::BadKey => "This is not a proper public key.",
            Self::ZeroShared => "This key exchange is broken or hostile.",
            Self::Stuck => "These key presses look automatic. No key was made.",
            Self::TestKey => "Test keys and real keys cannot be mixed.",
            Self::CableOnly => "A secret is only handed over by cable, in person.",
            Self::UsedUp => "This friendship has used every number. Meet again.",
            Self::Save => "The save could not be written. Nothing was sent.",
            Self::SaveLost => "This friendship cannot be read. Meet again.",
            Self::CompareFirst => "Compare the code with your friend first.",
            Self::NotNow => {
                "No renewal can go on now. Get a letter from your friend, write back, then ask again."
            }
            Self::Renewing => "The renewal is not finished. Write to each other first.",
            Self::Taken => "You already have a friendship with this number.",
        };
        f.write_str(text)
    }
}

/// Overwrite with zeros.
///
/// This is an effort and not a promise. The compiler may keep copies in registers, on the
/// stack or from a move, and the system may have written memory to disk.
pub fn wipe(bytes: &mut [u8]) {
    bytes.fill(0);
    black_box(bytes);
}

/// Secret bytes that are wiped when dropped, and never printed.
#[derive(PartialEq, Eq)]
pub struct Secret<const N: usize>([u8; N]);

impl<const N: usize> Secret<N> {
    pub fn new(mut bytes: [u8; N]) -> Self {
        let secret = Self(bytes);
        wipe(&mut bytes);
        secret
    }
    /// Filled by `make`, so that no second copy is needed.
    pub fn with(make: impl FnOnce(&mut [u8; N])) -> Self {
        let mut secret = Self([0; N]);
        make(&mut secret.0);
        secret
    }
    pub fn open(&self) -> &[u8; N] {
        &self.0
    }
    pub fn copy(&self) -> Self {
        Self(self.0)
    }
}

impl<const N: usize> Drop for Secret<N> {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

impl<const N: usize> fmt::Debug for Secret<N> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Secret({N} bytes)")
    }
}

/// Compare without stopping at the first difference. The lengths are not secret.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && black_box(difference(a, b)) == 0
}

/// Zero when equal. Looks at every byte.
pub fn difference(a: &[u8], b: &[u8]) -> u8 {
    a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b))
}

/// The first `N` bytes at `at`. The caller has checked the length.
pub fn take<const N: usize>(bytes: &[u8], at: usize) -> [u8; N] {
    bytes[at..at + N].try_into().expect("N bytes")
}

/// CRC-32 as in PNG and ZIP. It finds accidents and stops nobody.
pub fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = u32::MAX;
    for byte in parts.iter().copied().flatten() {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// CRC-16/CCITT-FALSE, the same one as in the saves and traces of the agent kit.
pub fn crc16(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xffff, |crc, byte| {
        (0..8).fold(crc ^ (u16::from(*byte) << 8), |crc, _| {
            (crc << 1) ^ (0x1021 & (crc >> 15).wrapping_neg())
        })
    })
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn unhex(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes();
    if !digits.len().is_multiple_of(2) || !digits.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    digits
        .chunks(2)
        .map(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok())
        .collect()
}

/// Takes the steps of a calculation, so that native code can be compared half way.
pub trait Notes {
    fn note(&mut self, name: &str, bytes: impl FnOnce() -> Vec<u8>);
}

/// Real use: the closure is never called and nothing is copied.
pub struct Quiet;

impl Notes for Quiet {
    fn note(&mut self, _: &str, _: impl FnOnce() -> Vec<u8>) {}
}

/// Recorded runs: every step under its name. Only ever used with fixed test keys.
#[derive(Default)]
pub struct Written(pub Vec<(String, Vec<u8>)>);

impl Notes for Written {
    fn note(&mut self, name: &str, bytes: impl FnOnce() -> Vec<u8>) {
        self.0.push((name.into(), bytes()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_give_their_published_check_values() {
        assert_eq!(crc32(&[b"1234", b"56789"]), 0xcbf4_3926);
        assert_eq!(crc16(b"123456789"), 0x29b1);
    }

    #[test]
    fn comparing_sees_every_byte_and_the_length() {
        let a = [7u8; 33];
        assert!(same(&a, &a) && same(&[], &[]));
        assert!(!same(&a, &a[..32]));
        for at in 0..33 {
            let mut b = a;
            b[at] ^= 0x80;
            assert!(!same(&a, &b), "{at}");
        }
    }

    #[test]
    fn hex_goes_both_ways_and_secrets_are_not_printed() {
        assert_eq!(unhex("00ffA1").unwrap(), [0, 255, 161]);
        assert_eq!(hex(&[0, 255, 161]), "00ffa1");
        assert!(unhex("0").is_none() && unhex("+1").is_none());
        assert_eq!(format!("{:?}", Secret::new([5; 4])), "Secret(4 bytes)");
    }
}
