//! Recorded exchanges for native code to match, byte for byte.
//!
//! Every key comes from a fixed label, so everything here is public. Each line is a name and
//! its bytes in hex, in the order in which they are made.

use super::bytes::{Notes, Quiet, Refusal, Written, hex};
use super::carry::State;
use super::chacha::{self, Poly1305};
use super::friend::{Friend, Vault};
use super::hpke::{self, Known, NOTHING};
use super::letter::{self, Kind, Writing};
use super::meet::{self, Path};
use super::mlkem::{self, ML_KEM_512, ML_KEM_768, Size};
use super::packet::{self, Greeting};
use super::random::{Pool, Press, SEED};
use super::wire::{Faults, Link, by_name};
use super::{distance, keccak, renew, x25519, xwing};

pub struct Run {
    pub name: &'static str,
    about: &'static str,
    notes: Written,
}

impl Run {
    pub fn to_text(&self) -> String {
        let mut out = format!(
            "# TEST VALUES. Every key in this file is public. Never use one.\n# {}\n\
             # Written by `cargo t4n link runs --write`. Byte order is docs/sealed-messages.md.\n",
            self.about
        );
        for (name, bytes) in &self.notes.0 {
            out += &format!("{name} = {}\n", hex(bytes));
        }
        out
    }
}

/// A fixed input for a run, the same on every machine.
fn fixed<const N: usize>(label: &str) -> [u8; N] {
    let mut out = [0; N];
    keccak::shake256(&[b"Tokens4 test value: ", label.as_bytes()], &mut out);
    out
}

fn name(text: &str) -> [u8; 12] {
    let mut out = [0; 12];
    out[..text.len()].copy_from_slice(text.as_bytes());
    out
}

/// Two test friends who met over a cable. The giver comes first.
pub fn met(label: &str, notes: &mut impl Notes) -> Result<[Friend; 2], Refusal> {
    let mut giver = Pool::for_tests(&format!("{label}, giver"));
    let mut taker = Pool::for_tests(&format!("{label}, taker"));
    let ask = meet::ask(&mut taker, name("Ada"))?;
    notes.note("ASK", || ask.clone());
    let (give, first) = meet::give(&mut giver, Path::Cable, &ask, name("Bea"))?;
    notes.note("GIVE", || give.clone());
    let second = meet::accept(&taker, Path::Cable, &[], &give)?;
    Ok([first, second])
}

/// A save of its own for a friend.
pub fn vault(friend: &Friend) -> Result<Vault<Vec<u8>>, Refusal> {
    Vault::erase_and_create(vec![0; Vault::<Vec<u8>>::SIZE], friend)
}

/// One letter with every value on the way, without a save.
fn noted(
    from: &mut Friend,
    pool: &mut Pool,
    kind: Kind,
    text: &[u8],
    notes: &mut impl Notes,
) -> Result<Vec<u8>, Refusal> {
    let mut writing = Writing::recorded(from, kind, text);
    loop {
        if let Some(letter) = writing.step(pool, notes)? {
            return Ok(letter);
        }
    }
}

type Made = Result<(), Refusal>;

fn primitives(notes: &mut Written) -> Made {
    let mut lanes = [0; 25];
    notes.note("keccak of zeros", || vec![0; 200]);
    keccak::permute(&mut lanes, notes);
    notes.note("sha3-256 of abc", || keccak::sha3_256(&[b"abc"]).to_vec());
    let (key, nonce) = (fixed::<32>("key"), fixed::<12>("nonce"));
    notes.note("key", || key.to_vec());
    notes.note("nonce", || nonce.to_vec());
    chacha::block(&key, 1, &nonce, notes);
    let text = b"Meet me at the pier at six.";
    notes.note("text", || text.to_vec());
    let mut poly = Poly1305::new(&key);
    poly.add(text);
    let tag = poly.finish();
    notes.note("poly1305 of text with key", || tag.to_vec());
    let (hidden, tag) = chacha::Job::seal(&key, &nonce, b"header", text.to_vec()).finish()?;
    notes.note("associated data", || b"header".to_vec());
    notes.note("sealed text", || hidden);
    notes.note("tag", || tag.to_vec());
    let (one, two) = (fixed::<32>("one"), fixed::<32>("two"));
    notes.note("x25519 key", || one.to_vec());
    let point = x25519::public_key(&two);
    notes.note("x25519 point", || point.to_vec());
    x25519::x25519(&one, &point, notes);
    Ok(())
}

fn ml_kem(size: &Size, notes: &mut Written) -> Made {
    let (d, z, m) = (fixed("d"), fixed("z"), fixed("m"));
    notes.note("d", || d.to_vec());
    notes.note("z", || z.to_vec());
    let (public, private) = mlkem::key_pair(size, &d, &z, notes);
    notes.note("public key", || public.clone());
    notes.note("private key", || private.0.clone());
    notes.note("m", || m.to_vec());
    let (_, mut sent) = mlkem::encapsulate(size, &public, &m, notes)?;
    notes.note("ciphertext", || sent.clone());
    mlkem::decapsulate(size, &private.0, &sent, notes)?;
    sent[0] ^= 1;
    notes.note("ciphertext with one bit changed", || sent[..1].to_vec());
    mlkem::decapsulate(size, &private.0, &sent, notes)?;
    Ok(())
}

fn exchange(notes: &mut Written) -> Made {
    let (private, chance) = (fixed("private"), fixed("chance"));
    notes.note("private key", || private.to_vec());
    let public = xwing::public_key(&private, notes);
    notes.note("public key", || public.clone());
    notes.note("chance", || chance.to_vec());
    let psk: [u8; 64] = fixed("psk");
    for (title, known) in [
        ("base mode", NOTHING),
        (
            "PSK mode",
            Known {
                psk: &psk,
                id: b"TESTpair",
            },
        ),
    ] {
        notes.note(&format!("{title}, psk"), || known.psk.to_vec());
        notes.note("psk id", || known.id.to_vec());
        let (sent, mut context) = hpke::send(&public, &chance, b"info", known, notes)?;
        notes.note("ciphertext", || sent.clone());
        let sealed = context.seal(b"", b"")?;
        notes.note("empty text sealed", || sealed);
        hpke::receive(&private, &sent, b"info", known, notes)?;
    }
    Ok(())
}

fn letters(notes: &mut Written) -> Made {
    let [mut bea, mut ada] = met("letters", notes)?;
    let code = bea.code()?;
    notes.note("code", || code.into_bytes());
    notes.note("record of the giver", || bea.to_bytes().open().to_vec());
    let mut pools = [
        Pool::for_tests("letters, one"),
        Pool::for_tests("letters, two"),
    ];
    let hello = noted(&mut bea, &mut pools[0], Kind::Hello, b"", notes)?;
    letter::open(&mut ada, &hello)?;
    let text = b"Meet me at the pier at six. Bring the map, and do not tell Cy.";
    let sent = noted(&mut ada, &mut pools[1], Kind::Text, text, notes)?;
    letter::open(&mut bea, &sent)?;
    notes.note("record of the giver after both", || {
        bea.to_bytes().open().to_vec()
    });
    Ok(())
}

fn renewal(notes: &mut Written) -> Made {
    let [mut bea, mut ada] = met("renewal", &mut Quiet)?;
    let mut pools = [
        Pool::for_tests("renewal, one"),
        Pool::for_tests("renewal, two"),
    ];
    let mut vaults = [vault(&bea)?, vault(&ada)?];
    let hello = noted(&mut bea, &mut pools[0], Kind::Hello, b"", &mut Quiet)?;
    letter::open(&mut ada, &hello)?;
    let hello = noted(&mut ada, &mut pools[1], Kind::Hello, b"", &mut Quiet)?;
    letter::open(&mut bea, &hello)?;
    notes.note("old secret", || bea.line.secret.open().to_vec());
    let public = renew::ask(&mut bea, &mut vaults[0], &mut pools[0], notes)?;
    let asked = noted(&mut bea, &mut pools[0], Kind::Renew, &public, notes)?;
    let asked = letter::open(&mut ada, &asked)?;
    let answer = renew::answer(&mut ada, &mut vaults[1], &mut pools[1], &asked, notes)?;
    renew::finish(&mut bea, &mut vaults[0], &answer, &mut Quiet)?;
    notes.note("new secret", || bea.line.secret.open().to_vec());
    let hello = noted(&mut bea, &mut pools[0], Kind::Hello, b"", notes)?;
    letter::open(&mut ada, &hello)?;
    Ok(())
}

fn at_a_distance(notes: &mut Written) -> Made {
    let mut pools = [
        Pool::for_tests("distance, one"),
        Pool::for_tests("distance, two"),
    ];
    let (invite, waiting) = distance::invite(&mut pools[0], name("Bea"), notes)?;
    notes.note("INVITE", || invite.clone());
    let (welcome, ada) = distance::welcome(&mut pools[1], &[], &invite, name("Ada"), notes)?;
    notes.note("WELCOME", || welcome.clone());
    let bea = distance::finish(&waiting, &welcome, &mut Quiet)?;
    for (title, friend) in [("code of one", bea), ("code of the other", ada)] {
        let code = friend.code()?;
        notes.note(title, || code.into_bytes());
    }
    Ok(())
}

fn packets(notes: &mut Written) -> Made {
    let (nes, gb) = (by_name("nes"), by_name("gb"));
    let (nes, gb) = nes.zip(gb).ok_or(Refusal::Shape)?;
    for speed in [nes, gb] {
        let hello = Greeting {
            machine: speed.machine,
            data: speed.data as u8,
            parcel: speed.parcel as u16,
        };
        notes.note(&format!("greeting of {}", speed.name), || hello.to_bytes());
    }
    let mut link = Link::new(4, Faults::all(60), nes, gb);
    let move_one = packet::play(1, b"knight to f3");
    let text = b"Good move. I have to think about that one for a while, so go and make some tea.";
    let move_two = packet::play(2, text);
    for (from, body) in [(0, move_one), (1, move_two)] {
        notes.note("parcel", || body.clone());
        link.load(from, packet::Kind::Play, &body);
        if link.run(from, notes) != Some(State::Done) {
            return Err(Refusal::Shape);
        }
    }
    Ok(())
}

fn chance(notes: &mut Written) -> Made {
    let mut pool = Pool::player();
    let mut store = fixed::<SEED>("seed in the save").to_vec();
    notes.note("seed in the save", || store.clone());
    pool.wake(&mut store, 0)?;
    notes.note("seed after waking", || store.clone());
    pool.mix(b"bytes from an adapter");
    notes.note("mixed in", || b"bytes from an adapter".to_vec());
    let values: [u8; 1350] = fixed("presses");
    let mut all = Vec::new();
    for (at, value) in (1..=u16::MAX).zip(values.chunks(3)) {
        let press = Press {
            key: value[0] & 15,
            fine: u16::from_le_bytes([value[1], value[2]]),
            frame: at * 20,
        };
        pool.press(press);
        all.push(press.key);
        all.extend(press.fine.to_le_bytes());
        all.extend(press.frame.to_le_bytes());
    }
    notes.note("presses: key, fine timer, frame", || all);
    let key = pool.key::<32>(b"first")?;
    notes.note("32 bytes for \"first\"", || key.open().to_vec());
    let salt = pool.salt::<16>(b"second")?;
    notes.note("16 bytes for \"second\"", || salt.to_vec());
    Ok(())
}

/// Every run, made now.
pub fn record() -> Result<Vec<Run>, Refusal> {
    type Make = fn(&mut Written) -> Made;
    let all: [(&str, &str, Make); 9] = [
        (
            "primitives",
            "SHA-3 round by round, ChaCha20-Poly1305, X25519 step by step.",
            primitives,
        ),
        (
            "ml-kem-512",
            "ML-KEM-512: a key pair, sending, opening, and a refused ciphertext.",
            |n| ml_kem(&ML_KEM_512, n),
        ),
        (
            "ml-kem-768",
            "ML-KEM-768: a key pair, sending, opening, and a refused ciphertext.",
            |n| ml_kem(&ML_KEM_768, n),
        ),
        (
            "exchange",
            "X-Wing and HPKE, in base mode and in PSK mode.",
            exchange,
        ),
        (
            "letters",
            "A meeting over a cable, and a letter each way.",
            letters,
        ),
        (
            "renewal",
            "A new secret for two friends, from X-Wing and the old secret.",
            renewal,
        ),
        (
            "distance",
            "Two friends who never met, and the code they compare.",
            at_a_distance,
        ),
        (
            "packets",
            "Plain play between two machines over a bad wire, with seed 4.",
            packets,
        ),
        (
            "chance",
            "From made-up key presses to random bytes.",
            chance,
        ),
    ];
    let made = all.into_iter().map(|(name, about, make)| {
        let mut notes = Written::default();
        make(&mut notes)?;
        Ok(Run { name, about, notes })
    });
    made.collect()
}
