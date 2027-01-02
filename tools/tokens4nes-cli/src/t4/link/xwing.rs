//! X-Wing, which is ML-KEM-768 and X25519 together: draft-connolly-cfrg-xwing-kem-11.
//!
//! A draft, not a standard. The same construction is MLKEM768-X25519 in
//! draft-irtf-cfrg-concrete-hybrid-kems-04 and KEM 0x647a in draft-ietf-hpke-pq-05.
//! It holds as long as SHA-3 holds and either of the two parts does.

use super::bytes::{Notes, Refusal, Secret, take};
use super::keccak::{sha3_256, shake256};
use super::mlkem::{self, ML_KEM_768, PrivateKey};
use super::x25519;

pub const PRIVATE: usize = 32;
pub const PUBLIC: usize = 1216;
pub const CIPHERTEXT: usize = 1120;
/// Random bytes that one sending side uses up.
pub const CHANCE: usize = 64;

const LABEL: [u8; 6] = [0x5c, 0x2e, 0x2f, 0x2f, 0x5e, 0x5c];
const ML_PUBLIC: usize = 1184;
const ML_CIPHERTEXT: usize = 1088;

struct Expanded {
    ml_private: PrivateKey,
    x_private: Secret<32>,
    public: Vec<u8>,
}

fn expand(private: &[u8; PRIVATE], notes: &mut impl Notes) -> Expanded {
    let seeds = Secret::<96>::with(|out| shake256(&[private], out));
    notes.note("d, z and the X25519 key", || seeds.open().to_vec());
    let d = Secret::new(take(seeds.open(), 0));
    let z = Secret::new(take(seeds.open(), 32));
    let x_private = Secret::new(take(seeds.open(), 64));
    let (mut public, ml_private) = mlkem::key_pair(&ML_KEM_768, d.open(), z.open(), notes);
    public.extend(x25519::public_key(x_private.open()));
    Expanded {
        ml_private,
        x_private,
        public,
    }
}

pub fn public_key(private: &[u8; PRIVATE], notes: &mut impl Notes) -> Vec<u8> {
    expand(private, notes).public
}

/// Section 5.3. Every part has a fixed length, so nothing else is needed between them.
fn combine(
    ml: &Secret<32>,
    x: &Secret<32>,
    x_ciphertext: &[u8],
    x_public: &[u8],
    notes: &mut impl Notes,
) -> Secret<32> {
    notes.note("ML-KEM secret", || ml.open().to_vec());
    notes.note("X25519 secret", || x.open().to_vec());
    let parts = [ml.open(), x.open(), x_ciphertext, x_public, &LABEL];
    let shared = Secret::new(sha3_256(&parts));
    notes.note("X-Wing secret", || shared.open().to_vec());
    shared
}

/// `chance` is fresh and secret: 32 bytes for ML-KEM, then 32 for X25519.
///
/// An all-zero X25519 result is refused. The draft does not ask for that, and RFC 7748
/// allows it. No honest key is affected.
pub fn encapsulate(
    public: &[u8],
    chance: &[u8; CHANCE],
    notes: &mut impl Notes,
) -> Result<(Secret<32>, Vec<u8>), Refusal> {
    if public.len() != PUBLIC {
        return Err(Refusal::BadKey);
    }
    let (ml_public, x_public) = public.split_at(ML_PUBLIC);
    let m = Secret::new(take(chance, 0));
    let x_private = Secret::new(take(chance, 32));
    let (ml, mut ciphertext) = mlkem::encapsulate(&ML_KEM_768, ml_public, m.open(), notes)?;
    let x = x25519::shared(x_private.open(), &take(x_public, 0))?;
    let x_ciphertext = x25519::public_key(x_private.open());
    let shared = combine(&ml, &x, &x_ciphertext, x_public, notes);
    ciphertext.extend(x_ciphertext);
    Ok((shared, ciphertext))
}

pub fn decapsulate(
    private: &[u8; PRIVATE],
    ciphertext: &[u8],
    notes: &mut impl Notes,
) -> Result<Secret<32>, Refusal> {
    if ciphertext.len() != CIPHERTEXT {
        return Err(Refusal::Shape);
    }
    let own = expand(private, &mut super::bytes::Quiet);
    let (ml_ciphertext, x_ciphertext) = ciphertext.split_at(ML_CIPHERTEXT);
    let ml = mlkem::decapsulate(&ML_KEM_768, &own.ml_private.0, ml_ciphertext, notes)?;
    let x = x25519::shared(own.x_private.open(), &take(x_ciphertext, 0))?;
    Ok(combine(
        &ml,
        &x,
        x_ciphertext,
        &own.public[ML_PUBLIC..],
        notes,
    ))
}
