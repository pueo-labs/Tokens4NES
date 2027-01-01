//! The part of HPKE that is used here: draft-ietf-hpke-hpke-06, the successor of RFC 9180,
//! with the algorithms of draft-ietf-hpke-pq-05.
//!
//! One suite only: MLKEM768-X25519 (X-Wing, 0x647a), SHAKE256 (0x0011) and ChaCha20Poly1305
//! (0x0003). SHAKE256 is a one-stage KDF, so no SHA-256 and no HKDF is needed.

use super::bytes::{Notes, Refusal, Secret, take};
use super::chacha::Job;
use super::keccak::Sponge;
use super::xwing;

/// Bytes of an exporter secret, called Nh in HPKE.
pub const SECRET: usize = 64;
/// The suite name: "HPKE", then KEM, KDF and AEAD, high byte first as HPKE wants.
pub type Suite = [u8; 10];
pub const HYBRID: Suite = *b"HPKE\x64\x7a\x00\x11\x00\x03";
/// The same with KEM number 0, which HPKE reserves. Used when the secret was handed over by
/// cable and no KEM took part. HPKE itself does not define this.
pub const BY_HAND: Suite = *b"HPKE\x00\x00\x00\x11\x00\x03";

/// The start of LabeledDerive of section 4.4: everything in front of the context.
fn labeled(suite: &Suite, input: &[&[u8]], label: &[u8], out: usize) -> Sponge {
    let mut sponge = Sponge::shake256();
    input.iter().for_each(|part| sponge.absorb(part));
    sponge.absorb(b"HPKE-v1");
    sponge.absorb(suite);
    sponge.absorb(&length(label.len()));
    sponge.absorb(label);
    sponge.absorb(&length(out));
    sponge
}

/// Two bytes, high byte first. Everything given to HPKE here is far below 65,536 bytes.
fn length(bytes: usize) -> [u8; 2] {
    u16::try_from(bytes)
        .expect("HPKE parts are short")
        .to_be_bytes()
}

/// Context.Export of section 5.3, before its context. Absorb the context in as many pieces as
/// needed, then finish and read exactly `out` bytes. The context has to hold something new each
/// time when the result is a key with a nonce.
pub fn exporting(suite: &Suite, secret: &Secret<SECRET>, out: usize) -> Sponge {
    labeled(suite, &[secret.open()], b"sec", out)
}

pub fn export(suite: &Suite, secret: &Secret<SECRET>, context: &[&[u8]], out: &mut [u8]) {
    let mut sponge = exporting(suite, secret, out.len());
    context.iter().for_each(|part| sponge.absorb(part));
    sponge.finish().read(out);
}

/// A secret both friends already have, and its public name. Empty means none (base mode).
#[derive(Clone, Copy)]
pub struct Known<'a> {
    pub psk: &'a [u8],
    pub id: &'a [u8],
}

pub const NOTHING: Known = Known { psk: &[], id: &[] };

/// What both sides hold after the exchange.
pub struct Context {
    key: Secret<32>,
    base_nonce: [u8; 12],
    sequence: u64,
    pub exporter: Secret<SECRET>,
}

impl Context {
    /// The key schedule of section 5.1.
    fn new(
        shared: &Secret<32>,
        info: &[u8],
        known: Known,
        notes: &mut impl Notes,
    ) -> Result<Self, Refusal> {
        if known.psk.is_empty() != known.id.is_empty() {
            return Err(Refusal::Shape);
        }
        let mode = [u8::from(!known.psk.is_empty())];
        let psk_length = length(known.psk.len());
        let secrets = [&psk_length[..], known.psk, &length(32), shared.open()];
        let mut sponge = labeled(&HYBRID, &secrets, b"secret", 108);
        sponge.absorb(&mode);
        for part in [known.id, info] {
            sponge.absorb(&length(part.len()));
            sponge.absorb(part);
        }
        let all = Secret::<108>::with(|out| sponge.finish().read(out));
        let context = Self {
            key: Secret::new(take(all.open(), 0)),
            base_nonce: take(all.open(), 32),
            sequence: 0,
            exporter: Secret::new(take(all.open(), 44)),
        };
        notes.note("HPKE key", || context.key.open().to_vec());
        notes.note("HPKE base nonce", || context.base_nonce.to_vec());
        notes.note("HPKE exporter secret", || context.exporter.open().to_vec());
        Ok(context)
    }

    fn next_nonce(&mut self) -> Result<[u8; 12], Refusal> {
        let mut nonce = self.base_nonce;
        let number = self.sequence.to_be_bytes();
        nonce[4..].iter_mut().zip(number).for_each(|(a, b)| *a ^= b);
        self.sequence = self.sequence.checked_add(1).ok_or(Refusal::UsedUp)?;
        Ok(nonce)
    }

    pub fn seal(&mut self, aad: &[u8], text: &[u8]) -> Result<Vec<u8>, Refusal> {
        let nonce = self.next_nonce()?;
        let (mut out, tag) = Job::seal(self.key.open(), &nonce, aad, text.to_vec()).finish()?;
        out.extend(tag);
        Ok(out)
    }

    pub fn open(&mut self, aad: &[u8], sealed: &[u8]) -> Result<Vec<u8>, Refusal> {
        let (hidden, tag) = sealed.split_last_chunk().ok_or(Refusal::Shape)?;
        let before = self.sequence;
        let nonce = self.next_nonce()?;
        let job = Job::open(self.key.open(), &nonce, aad, hidden.to_vec(), *tag);
        let opened = job.finish();
        if opened.is_err() {
            self.sequence = before;
        }
        opened.map(|(text, _)| text)
    }
}

/// SetupBaseS, or SetupPSKS when something is known. Gives what to send, and the context.
pub fn send(
    public: &[u8],
    chance: &[u8; xwing::CHANCE],
    info: &[u8],
    known: Known,
    notes: &mut impl Notes,
) -> Result<(Vec<u8>, Context), Refusal> {
    let (shared, sent) = xwing::encapsulate(public, chance, notes)?;
    Ok((sent, Context::new(&shared, info, known, notes)?))
}

/// SetupBaseR, or SetupPSKR.
pub fn receive(
    private: &[u8; xwing::PRIVATE],
    sent: &[u8],
    info: &[u8],
    known: Known,
    notes: &mut impl Notes,
) -> Result<Context, Refusal> {
    let shared = xwing::decapsulate(private, sent, notes)?;
    Context::new(&shared, info, known, notes)
}
