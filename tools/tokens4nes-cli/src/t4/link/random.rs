//! Chance from the player's own timing, counted carefully, and a refusal until there is enough.
//!
//! Key presses go into SHA3-512. What comes out feeds XDRBG-256 on SHAKE256, by Kelsey, Lucks
//! and Müller (ToSC 2024, issue 1, pages 5 to 34), in the form that NIST's ACVP vectors test.
//! NIST has not standardised it: SP 800-90A Rev. 2 is only a call for comments so far.
//!
//! The chance in a press is the value of a fast timer at the moment the key goes down. Native
//! code must wait for the key in a loop that reads key and timer again and again without a
//! pause. Reading them once a frame gives nothing but the number of frames, which someone can
//! guess. The timer should run at about 250 kHz or faster. "At most 1 bit a press" is a
//! judgement. Nobody has measured it on any machine.
//!
//! An adapter's random bytes and a seed from the save are mixed in and count for nothing. An
//! adapter could know its bytes, and a restored save brings back the same seed.

use super::bytes::{Refusal, Secret, same};
use super::friend::Store;
use super::keccak::{Sponge, shake256};
use std::hint::black_box;

/// Counted presses before a secret or a private key may be made: 1.5 times 256 bits.
pub const FOR_KEYS: u32 = 384;
/// Counted presses in this session before a letter may be sealed. A letter's salt has to be
/// new and not secret, and [`super::letter`] also makes it from the text itself.
pub const FOR_LETTERS: u32 = 64;
/// Bytes of the seed in a save.
pub const SEED: usize = 64;
/// Frames that must pass between two presses that count.
pub const APART: u16 = 3;
/// How many earlier gaps a new one is compared with. A pattern that repeats after this many
/// presses or fewer counts for nothing.
pub const EARLIER: usize = 16;
/// Two gaps closer than this are the same gap.
pub const NEAR: u16 = 16;
/// Health tests of SP 800-90B, section 4.4, for 1 bit a sample and a false alarm of 2^-20.
pub const SAME_IN_A_ROW: u32 = 21;
pub const WINDOW: u32 = 512;
pub const SAME_IN_WINDOW: u32 = 311;

/// One key going down. Releases and automatic repeats are not presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub key: u8,
    /// A counter that runs much faster than the screen, read in the loop that waits for the
    /// key. Read only once a frame, it says nothing new.
    pub fine: u16,
    /// Frames since power-on.
    pub frame: u16,
}

/// The generator. The state is replaced after every use, so old output stays hidden.
struct Generator {
    state: Secret<64>,
    /// Made from enough presses for keys.
    strong: bool,
}

/// How XDRBG joins its inputs: the use and the length of `extra` in one byte.
fn xof(state: &[&[u8]], extra: &[u8], purpose: u8, out: &mut [u8]) {
    assert!(extra.len() <= 84, "the draft allows 84 extra bytes");
    let end = [purpose * 85 + extra.len() as u8];
    let mut parts = state.to_vec();
    parts.extend([extra, &end]);
    shake256(&parts, out);
}

impl Generator {
    fn start(seed: &[u8], extra: &[u8]) -> Self {
        Self {
            state: Secret::with(|state| xof(&[seed], extra, 0, state)),
            strong: false,
        }
    }
    fn stir(&mut self, seed: &[u8], extra: &[u8]) {
        self.state = Secret::with(|state| xof(&[self.state.open(), seed], extra, 1, state));
    }
    fn draw(&mut self, extra: &[u8], out: &mut [u8]) {
        let mut both = vec![0; 64 + out.len()];
        xof(&[self.state.open()], extra, 2, &mut both);
        self.state = Secret::with(|state| state.copy_from_slice(&both[..64]));
        out.copy_from_slice(&both[64..]);
        super::bytes::wipe(&mut both);
    }
}

/// Everything gathered since power-on.
pub struct Pool {
    test: bool,
    presses: Sponge,
    /// Counted presses that nothing has been made from yet.
    fresh: u32,
    last: Option<Press>,
    /// The last gaps between presses, and how much each differed from the one before.
    gaps: [u16; EARLIER],
    changes: [u16; EARLIER],
    stuck: bool,
    in_a_row: u32,
    window: (u8, u32, u32),
    generator: Option<Generator>,
}

impl Pool {
    /// A pool that only the player's presses can fill.
    pub fn player() -> Self {
        Self {
            test: false,
            presses: Sponge::sha3_512(),
            fresh: 0,
            last: None,
            gaps: [0; EARLIER],
            changes: [0; EARLIER],
            stuck: false,
            in_a_row: 0,
            window: (0, 0, 0),
            generator: None,
        }
    }

    /// A pool with no chance in it at all. Everything made from it is marked as a test.
    pub fn for_tests(label: &str) -> Self {
        let mut generator = Generator::start(label.as_bytes(), b"test only");
        generator.strong = true;
        let mut pool = Self::player();
        pool.test = true;
        pool.generator = Some(generator);
        pool
    }

    pub fn is_test(&self) -> bool {
        self.test
    }

    /// Take a press in. Every press is mixed in, and few things count: at most 1 bit, and
    /// nothing for a press that comes too soon or in step with the ones before. That finds
    /// autofire and short patterns. It cannot find a clever machine.
    pub fn press(&mut self, press: Press) -> bool {
        let [f0, f1] = press.fine.to_le_bytes();
        let [g0, g1] = press.frame.to_le_bytes();
        self.presses.absorb(&[press.key, 0, f0, f1, g0, g1]);
        let Some(last) = self.last.replace(press) else {
            return false;
        };
        let gap = press.fine.wrapping_sub(last.fine);
        let change = gap.wrapping_sub(self.gaps[0]);
        let in_step = seen(&self.gaps, gap) || seen(&self.changes, change);
        let apart = press.frame.wrapping_sub(last.frame) >= APART;
        self.watch(gap as u8, self.gaps[0] as u8);
        for (kept, new) in [(&mut self.gaps, gap), (&mut self.changes, change)] {
            kept.rotate_right(1);
            kept[0] = new;
        }
        let counts = apart && !in_step && !self.stuck;
        self.fresh += u32::from(counts);
        counts
    }

    /// The repetition count test and the adaptive proportion test.
    fn watch(&mut self, sample: u8, before: u8) {
        self.in_a_row = if sample == before {
            self.in_a_row + 1
        } else {
            1
        };
        let (first, seen, equal) = &mut self.window;
        if *seen == 0 {
            (*first, *equal) = (sample, 0);
        }
        *seen = (*seen + 1) % WINDOW;
        *equal += u32::from(sample == *first);
        if self.in_a_row >= SAME_IN_A_ROW || *equal >= SAME_IN_WINDOW {
            self.stuck = true;
            self.generator = None;
        }
    }

    /// Mix in bytes from anywhere else: an adapter, noise, arrival times. They never count.
    pub fn mix(&mut self, bytes: &[u8]) {
        for piece in bytes.chunks(255) {
            // The second byte tells this from a press.
            self.presses.absorb(&[piece.len() as u8, 1]);
            self.presses.absorb(piece);
        }
    }

    /// Use the seed in the save, after its replacement has been written and read back.
    /// The saved seed does not show which one was used before it.
    pub fn wake(&mut self, store: &mut impl Store, at: usize) -> Result<(), Refusal> {
        let old = Secret::<SEED>::with(|seed| store.read(at, seed));
        let mut generator = Generator::start(old.open(), b"t4-seed");
        let next = Secret::<SEED>::with(|out| generator.draw(b"next", out));
        keep_seed(store, at, &next)?;
        let used = Secret::<SEED>::with(|out| generator.draw(b"now", out));
        self.mix(used.open());
        Ok(())
    }

    /// Leave a better seed for next time. Only worth doing once there is enough for a key.
    pub fn rest(&mut self, store: &mut impl Store, at: usize) -> Result<(), Refusal> {
        keep_seed(store, at, &self.key(b"t4-seed")?)
    }

    fn ready(&self, keys: bool) -> Result<(), Refusal> {
        if self.stuck {
            return Err(Refusal::Stuck);
        }
        let have = self.generator.as_ref().is_some_and(|g| g.strong || !keys);
        let need = if keys { FOR_KEYS } else { FOR_LETTERS };
        if have || self.fresh >= need {
            return Ok(());
        }
        Err(Refusal::NeedPresses(need - self.fresh))
    }

    pub fn ready_for_keys(&self) -> Result<(), Refusal> {
        self.ready(true)
    }

    pub fn ready_for_letters(&self) -> Result<(), Refusal> {
        self.ready(false)
    }

    /// Presses are only ever used in one lump. Letting a few in at a time would let someone
    /// who sees the output guess them a few at a time.
    fn generator(&mut self, keys: bool) -> Result<&mut Generator, Refusal> {
        self.ready(keys)?;
        let strong = self.fresh >= FOR_KEYS;
        if strong || self.generator.is_none() {
            let presses = std::mem::replace(&mut self.presses, Sponge::sha3_512());
            let seed = Secret::<64>::with(|seed| presses.finish().read(seed));
            self.fresh = 0;
            match &mut self.generator {
                Some(generator) => generator.stir(seed.open(), b"t4-link"),
                None => self.generator = Some(Generator::start(seed.open(), b"t4-link")),
            }
            let generator = self.generator.as_mut().expect("made above");
            generator.strong |= strong;
        }
        Ok(self.generator.as_mut().expect("made above or before"))
    }

    /// Secret bytes for a key. `extra` is anything that differs between uses.
    pub fn key<const N: usize>(&mut self, extra: &[u8]) -> Result<Secret<N>, Refusal> {
        let generator = self.generator(true)?;
        Ok(Secret::with(|out| generator.draw(extra, out)))
    }

    /// Public bytes that should never come twice.
    pub fn salt<const N: usize>(&mut self, extra: &[u8]) -> Result<[u8; N], Refusal> {
        let mut out = [0; N];
        self.generator(false)?.draw(extra, &mut out);
        Ok(out)
    }
}

/// Whether nearly the same value is among the earlier ones. The timer goes round, so this does.
fn seen(earlier: &[u16], new: u16) -> bool {
    let far = |old: &u16| new.wrapping_sub(*old).min(old.wrapping_sub(new));
    earlier.iter().any(|old| far(old) < NEAR)
}

fn keep_seed(store: &mut impl Store, at: usize, seed: &Secret<SEED>) -> Result<(), Refusal> {
    store.write(at, seed.open());
    let found = Secret::<SEED>::with(|found| store.read(at, found));
    let kept = same(found.open(), seed.open());
    kept.then_some(()).ok_or(Refusal::Save)
}

impl Drop for Pool {
    fn drop(&mut self) {
        (self.last, self.fresh) = (None, 0);
        (self.gaps, self.changes) = ([0; EARLIER], [0; EARLIER]);
        black_box(self);
    }
}

/// The generator on its own, for the official vectors: seed, then `(seed, extra)` for a stir
/// or `(None, extra)` for output. Gives the last output.
pub fn official(
    seed: &[u8],
    personal: &[u8],
    steps: &[(Option<Vec<u8>>, Vec<u8>)],
    length: usize,
) -> Vec<u8> {
    let mut generator = Generator::start(seed, personal);
    let mut out = vec![0; length];
    for (seed, extra) in steps {
        match seed {
            Some(seed) => generator.stir(seed, extra),
            None => generator.draw(extra, &mut out),
        }
    }
    out
}
