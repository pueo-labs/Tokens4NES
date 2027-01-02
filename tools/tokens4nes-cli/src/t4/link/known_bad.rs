//! What has to be refused, and why.

use super::bytes::{Quiet, Refusal, crc32};
use super::carry::{AGAIN, Answerer, State};
use super::distance;
use super::friend::{Friend, RECORD, SLOT, TEST_ID, Vault, World};
use super::hpke;
use super::letter::{self, HEADER, Kind, LONGEST, OVERHEAD, Opened};
use super::meet::{self, Path};
use super::mlkem::{self, ML_KEM_512, ML_KEM_768};
use super::packet::{Finder, Kind as Parcel, Packet};
use super::random::{APART, FOR_KEYS, FOR_LETTERS, Pool, Press};
use super::runs::{met, vault};
use super::wire::{Dice, Faults, Link, by_name};
use super::{renew, x25519, xwing};

/// Two test friends with their saves. 0 gave the secret and 1 took it.
pub struct Pair {
    pub friends: [Friend; 2],
    pub vaults: [Vault<Vec<u8>>; 2],
    pub pools: [Pool; 2],
}

impl Pair {
    pub fn new(label: &str) -> Self {
        let pools = ["one", "two"].map(|end| Pool::for_tests(&format!("{label}, {end}")));
        Self::with(met(label, &mut Quiet).unwrap(), pools)
    }
    pub fn with(friends: [Friend; 2], pools: [Pool; 2]) -> Self {
        Self {
            vaults: [0, 1].map(|at| vault(&friends[at]).unwrap()),
            friends,
            pools,
        }
    }
    /// Two who met at a distance and have not compared their codes.
    pub fn far(label: &str) -> Self {
        let mut pools = ["one", "two"].map(|end| Pool::for_tests(&format!("{label}, {end}")));
        let (invite, waiting) = distance::invite(&mut pools[0], [1; 12], &mut Quiet).unwrap();
        let (welcome, two) =
            distance::welcome(&mut pools[1], &[], &invite, [2; 12], &mut Quiet).unwrap();
        let one = distance::finish(&waiting, &welcome, &mut Quiet).unwrap();
        Self::with([one, two], pools)
    }
    /// Power off and on, with the save as it was at some moment.
    pub fn restart(&mut self, at: usize, save: Vec<u8>) {
        (self.vaults[at], self.friends[at]) = Vault::open(save, World::Test).unwrap();
    }
    /// Both have opened a letter of the other.
    pub fn proven(label: &str) -> Self {
        let mut pair = Self::new(label);
        for from in 0..2 {
            let hello = pair.try_write(from, Kind::Hello, b"").unwrap();
            pair.open(1 - from, &hello).unwrap();
        }
        pair
    }
    pub fn try_write(&mut self, from: usize, kind: Kind, text: &[u8]) -> Result<Vec<u8>, Refusal> {
        let (friend, vault) = (&mut self.friends[from], &mut self.vaults[from]);
        letter::write(friend, vault, &mut self.pools[from], kind, text)
    }
    pub fn write(&mut self, from: usize, text: &[u8]) -> Vec<u8> {
        self.try_write(from, Kind::Text, text).unwrap()
    }
    pub fn open(&mut self, at: usize, letter: &[u8]) -> Result<Opened, Refusal> {
        letter::open(&mut self.friends[at], letter)
    }
    /// The sealed letter that asks for a renewal.
    pub fn ask_letter(&mut self, from: usize) -> Vec<u8> {
        let (friend, vault) = (&mut self.friends[from], &mut self.vaults[from]);
        let public = renew::ask(friend, vault, &mut self.pools[from], &mut Quiet).unwrap();
        self.try_write(from, Kind::Renew, &public).unwrap()
    }
    /// The same, opened by the other.
    pub fn ask(&mut self, from: usize) -> Opened {
        let letter = self.ask_letter(from);
        self.open(1 - from, &letter).unwrap()
    }
    pub fn answer(&mut self, at: usize, asked: &Opened) -> Result<Vec<u8>, Refusal> {
        let (friend, vault) = (&mut self.friends[at], &mut self.vaults[at]);
        renew::answer(friend, vault, &mut self.pools[at], asked, &mut Quiet)
    }
    pub fn finish(&mut self, at: usize, answer: &[u8]) -> Result<(), Refusal> {
        renew::finish(
            &mut self.friends[at],
            &mut self.vaults[at],
            answer,
            &mut Quiet,
        )
    }
}

pub fn play_keys(pool: &mut Pool, seed: u64, presses: u16) {
    let mut dice = Dice(seed);
    for n in 0..presses {
        let (key, fine) = (dice.below(8) as u8, dice.next() as u16);
        pool.press(Press {
            key,
            fine,
            frame: n * 2 * APART,
        });
    }
}

/// Made-up presses. Only good enough to open the gate in a test.
pub fn real_player(seed: u64, presses: u16) -> Pool {
    let mut pool = Pool::player();
    play_keys(&mut pool, seed, presses);
    pool
}

// Letters

#[test]
fn every_changed_or_cut_letter_is_refused_and_changes_nothing() {
    let mut pair = Pair::new("changed");
    let letter = pair.write(0, b"Six o'clock.");
    let before = pair.friends[1].to_bytes();
    for bit in 0..8 * letter.len() {
        let mut bad = letter.clone();
        bad[bit / 8] ^= 1 << (bit % 8);
        assert!(pair.open(1, &bad).is_err(), "bit {bit}");
    }
    for length in 0..letter.len() {
        assert!(pair.open(1, &letter[..length]).is_err(), "length {length}");
    }
    assert!(pair.open(1, &[&letter[..], b"x"].concat()).is_err());
    assert_eq!(pair.friends[1].to_bytes(), before);
    // The text and the tag are refused for the right reason.
    for at in [HEADER - 1, HEADER, letter.len() - 1] {
        let mut bad = letter.clone();
        bad[at] ^= 1;
        assert_eq!(pair.open(1, &bad), Err(Refusal::NotGenuine));
    }
    pair.open(1, &letter).unwrap();
}

#[test]
fn a_letter_for_someone_else_is_refused() {
    let (mut pair, mut other) = (Pair::new("us"), Pair::new("them"));
    let letter = other.write(0, b"not for you");
    assert_eq!(pair.open(1, &letter), Err(Refusal::Stranger));
    // And when the public name is changed to fit, the key does not.
    let mut forged = letter;
    forged[4..12].copy_from_slice(&pair.friends[1].id);
    assert_eq!(pair.open(1, &forged), Err(Refusal::NotGenuine));
}

#[test]
fn our_own_letter_sent_back_is_refused() {
    let mut pair = Pair::new("mirror");
    let mut letter = pair.write(0, b"hello");
    assert_eq!(pair.open(0, &letter), Err(Refusal::Mirror));
    letter[2] ^= 1;
    assert_eq!(pair.open(0, &letter), Err(Refusal::NotGenuine));
}

#[test]
fn a_replayed_letter_is_refused() {
    let mut pair = Pair::new("replay");
    let letters: Vec<_> = (0..40).map(|n| pair.write(0, &[n])).collect();
    for letter in &letters {
        pair.open(1, letter).unwrap();
    }
    for (n, letter) in letters.iter().enumerate() {
        let why = match n {
            0..8 => Refusal::TooOld,
            _ => Refusal::Repeat,
        };
        assert_eq!(pair.open(1, letter), Err(why), "{n}");
    }
}

#[test]
fn a_save_put_back_is_noticed_and_heals() {
    let mut pair = Pair::new("back");
    let first = pair.write(0, b"first");
    pair.open(1, &first).unwrap();
    let old = pair.vaults[0].store.clone();
    let sent = [pair.write(0, b"second"), pair.write(0, b"third")];
    sent.iter().for_each(|letter| {
        pair.open(1, letter).unwrap();
    });
    // The save goes back, and the machine starts again with other chance.
    pair.restart(0, old);
    assert_eq!(pair.friends[0].line.next, 2);
    pair.pools[0] = Pool::for_tests("another day");
    let clash = pair.write(0, b"other second");
    assert_eq!(
        clash[14..18],
        sent[0][14..18],
        "the test needs the same number"
    );
    assert_ne!(clash[18..34], sent[0][18..34]);
    assert_eq!(pair.open(1, &clash), Err(Refusal::WentBack));
    // One letter from the friend moves the numbers on.
    let back = pair.write(1, b"yours came twice");
    assert!(pair.open(0, &back).unwrap().we_went_back);
    let next = pair.write(0, b"again");
    pair.open(1, &next).unwrap();
}

#[test]
fn a_lost_save_says_so() {
    let lost = |save: Vec<u8>| Vault::open(save, World::Test).map(|_| ()).unwrap_err();
    assert_eq!(lost(vec![0; 2 * SLOT]), Refusal::SaveLost);
    assert_eq!(lost(vec![0xff; 2 * SLOT]), Refusal::SaveLost);
    let mut pair = Pair::new("lost");
    pair.write(0, b"");
    pair.write(0, b"");
    for at in 0..2 {
        pair.vaults[0].store[at * SLOT + 9] ^= 1;
    }
    assert_eq!(lost(pair.vaults[0].store.clone()), Refusal::SaveLost);
}

#[test]
fn numbers_run_out_instead_of_going_round() {
    let mut pair = Pair::new("numbers");
    pair.friends[0].line.next = u32::MAX;
    let refused = pair.try_write(0, Kind::Text, b"");
    assert_eq!(refused, Err(Refusal::UsedUp));
    pair.friends[0].line.next = u32::MAX - 1;
    pair.write(0, b"the last one");
    assert_eq!(pair.try_write(0, Kind::Text, b""), Err(Refusal::UsedUp));
}

#[test]
fn a_letter_that_is_too_long_uses_no_number() {
    let mut pair = Pair::new("long");
    let long = vec![0; LONGEST + 1];
    assert_eq!(pair.try_write(0, Kind::Text, &long), Err(Refusal::Shape));
    assert_eq!(pair.friends[0].line.next, 1);
    assert_eq!(
        pair.open(1, &vec![1; OVERHEAD + LONGEST + 1]),
        Err(Refusal::Shape)
    );
}

#[test]
fn an_unknown_version_or_recipe_is_refused_by_name() {
    let mut pair = Pair::proven("versions");
    let letter = pair.write(0, b"");
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    let mut taker = Pool::for_tests("t");
    let ask = meet::ask(&mut taker, [0; 12]).unwrap();
    for at in [0, 3] {
        let bad = |message: &[u8]| {
            let mut bad = message.to_vec();
            bad[at] += 1;
            bad
        };
        assert_eq!(pair.open(1, &bad(&letter)), Err(Refusal::Version));
        assert_eq!(pair.finish(0, &bad(&answer)), Err(Refusal::Version));
        let given = meet::give(&mut taker, Path::Cable, &bad(&ask), [0; 12]);
        assert_eq!(given.unwrap_err(), Refusal::Version);
    }
}

// Meetings and renewal

#[test]
fn the_secret_never_leaves_the_cable() {
    let mut pool = Pool::for_tests("relay");
    let ask = meet::ask(&mut pool, [0; 12]).unwrap();
    let given = meet::give(&mut pool, Path::Relayed, &ask, [0; 12]);
    assert_eq!(given.unwrap_err(), Refusal::CableOnly);
    let (give, _) = meet::give(&mut pool, Path::Cable, &ask, [0; 12]).unwrap();
    let taken = meet::accept(&pool, Path::Relayed, &[], &give);
    assert_eq!(taken.unwrap_err(), Refusal::CableOnly);
    for length in 0..give.len() {
        assert!(meet::accept(&pool, Path::Cable, &[], &give[..length]).is_err());
    }
    let mut empty = give;
    empty[12..76].fill(0);
    let taken = meet::accept(&pool, Path::Cable, &[], &empty);
    assert_eq!(taken.unwrap_err(), Refusal::BadKey);
}

#[test]
fn a_giver_put_back_gives_two_friends_two_secrets() {
    let secret = |who: &str| {
        let ask = meet::ask(&mut Pool::for_tests(who), [0; 12]).unwrap();
        let mut giver = Pool::for_tests("put back");
        let (_, friend) = meet::give(&mut giver, Path::Cable, &ask, [0; 12]).unwrap();
        friend.line.secret.copy()
    };
    assert_ne!(secret("Ada"), secret("Cy"));
}

#[test]
fn a_changed_answer_is_refused_and_changes_nothing() {
    let mut pair = Pair::proven("bad answer");
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    let before = pair.friends[0].to_bytes();
    // Header, both halves of the ciphertext, and the tag.
    for at in (0..answer.len())
        .step_by(61)
        .chain([13, 14, 1101, 1102, 1133, 1149])
    {
        let mut bad = answer.clone();
        bad[at] ^= 1;
        assert!(pair.finish(0, &bad).is_err(), "byte {at}");
    }
    for length in [0, 13, 14, 1133, answer.len() - 1] {
        assert_eq!(pair.finish(0, &answer[..length]), Err(Refusal::Shape));
    }
    assert_eq!(pair.friends[0].to_bytes(), before);
    pair.finish(0, &answer).unwrap();
    assert_eq!(pair.finish(0, &answer), Err(Refusal::NotNow));
}

/// Someone who broke X-Wing, or swapped the public key, still lacks the old secret.
#[test]
fn a_renewal_needs_the_old_secret() {
    let mut pair = Pair::proven("old secret");
    let asked = pair.ask(0);
    let mut secret = *pair.friends[1].line.secret.open();
    secret[0] ^= 1;
    pair.friends[1].line.secret = super::bytes::Secret::new(secret);
    let answer = pair.answer(1, &asked).unwrap();
    assert_eq!(pair.finish(0, &answer), Err(Refusal::NotGenuine));
}

#[test]
fn a_renewal_waits_for_proof_and_for_the_code() {
    let mut pair = Pair::new("unproven");
    for (checked, why) in [(true, Refusal::NotNow), (false, Refusal::CompareFirst)] {
        pair.friends[0].checked = checked;
        let (friend, vault) = (&mut pair.friends[0], &mut pair.vaults[0]);
        let asked = renew::ask(friend, vault, &mut pair.pools[0], &mut Quiet);
        assert_eq!(asked, Err(why));
    }
}

#[test]
fn badly_made_public_keys_are_refused_everywhere() {
    let mut pair = Pair::proven("bad key");
    let good = pair.ask(0);
    let (asked, good) = (&good, &good.text);
    // The first number becomes 4095, which is more than 3328.
    let mut large = good.clone();
    large[0] = 0xff;
    large[1] |= 0x0f;
    // Exactly the modulus is the smallest number that is wrong.
    let mut modulus = good.clone();
    modulus[0] = 0x01;
    modulus[1] = modulus[1] & 0xf0 | 0x0d;
    let mut point = good.clone();
    point[1184..].fill(0);
    for (bad, why) in [
        (&large[..], Refusal::BadKey),
        (&modulus, Refusal::BadKey),
        (&point, Refusal::ZeroShared),
        (&good[1..], Refusal::BadKey),
    ] {
        let bad_ask = Opened {
            text: bad.to_vec(),
            ..*asked
        };
        assert_eq!(pair.answer(1, &bad_ask), Err(why));
        let sent = xwing::encapsulate(bad, &[1; 64], &mut Quiet);
        assert_eq!(sent.map(|_| ()), Err(why));
    }
    pair.answer(1, asked).unwrap();
}

#[test]
fn ml_kem_checks_its_inputs() {
    for size in [&ML_KEM_512, &ML_KEM_768] {
        let (public, private) = mlkem::key_pair(size, &[1; 32], &[2; 32], &mut Quiet);
        // Every number of the key, at its largest good value and one above it.
        for at in 0..(public.len() - 32) / 3 * 2 {
            for (value, good) in [(3328u16, true), (3329, false)] {
                let mut key = public.clone();
                let [a, b, c] = &mut key[at / 2 * 3..][..3] else {
                    unreachable!()
                };
                if at % 2 == 0 {
                    (*a, *b) = (value as u8, *b & 0xf0 | (value >> 8) as u8);
                } else {
                    (*b, *c) = (*b & 0x0f | (value << 4) as u8, (value >> 4) as u8);
                }
                let found = mlkem::check_public_key(size, &key).is_ok();
                assert_eq!(found, good, "number {at}, {value}");
            }
        }
        let (_, sent) = mlkem::encapsulate(size, &public, &[3; 32], &mut Quiet).unwrap();
        for (private, sent) in [(&private.0[..], &sent[1..]), (&private.0[1..], &sent[..])] {
            let refused = mlkem::decapsulate(size, private, sent, &mut Quiet);
            assert_eq!(refused.unwrap_err(), Refusal::Shape);
        }
        let mut damaged = private.0.clone();
        // A byte of the hash of the public key inside the private key.
        let at = damaged.len() - 64;
        damaged[at] ^= 1;
        assert!(mlkem::check_private_key(size, &damaged).is_err());
    }
}

/// FIPS 203: a changed ciphertext gives a secret that says nothing, and no error.
#[test]
fn a_changed_ciphertext_gives_another_secret() {
    for size in [&ML_KEM_512, &ML_KEM_768] {
        let (public, private) = mlkem::key_pair(size, &[1; 32], &[2; 32], &mut Quiet);
        let (shared, sent) = mlkem::encapsulate(size, &public, &[3; 32], &mut Quiet).unwrap();
        let open = |sent: &[u8]| mlkem::decapsulate(size, &private.0, sent, &mut Quiet).unwrap();
        assert_eq!(open(&sent), shared);
        let mut found = Vec::new();
        for at in (0..sent.len()).step_by(37).chain([sent.len() - 1]) {
            let mut bad = sent.clone();
            bad[at] ^= 0x80;
            let other = open(&bad);
            assert_ne!(other, shared, "byte {at}");
            assert_eq!(other, open(&bad));
            found.push(other);
        }
        assert!(found.windows(2).all(|two| two[0] != two[1]));
    }
}

/// Points of small order, from RFC 7748, section 6.1, and the curve itself.
#[test]
fn an_x25519_result_of_zero_is_refused() {
    let mut points = vec![[0; 32]; 5];
    points[1][0] = 1;
    points[2] = [0xff; 32];
    points[2][0] = 0xed;
    points[2][31] = 0x7f;
    points[3] = points[2];
    points[3][0] = 0xec;
    points[4] = points[2];
    points[4][0] = 0xee;
    let private = [5; 32];
    let public = xwing::public_key(&private, &mut Quiet);
    let (_, sent) = xwing::encapsulate(&public, &[6; 64], &mut Quiet).unwrap();
    for point in points {
        assert_eq!(x25519::shared(&[7; 32], &point), Err(Refusal::ZeroShared));
        let mut bad = public.clone();
        bad[1184..].copy_from_slice(&point);
        let refused = xwing::encapsulate(&bad, &[6; 64], &mut Quiet);
        assert_eq!(refused.map(|_| ()), Err(Refusal::ZeroShared));
        let mut bad = sent.clone();
        bad[1088..].copy_from_slice(&point);
        let refused = hpke::receive(&private, &bad, b"", hpke::NOTHING, &mut Quiet);
        assert_eq!(refused.map(|_| ()), Err(Refusal::ZeroShared));
    }
}

// At a distance

/// Someone in the middle is a friend of both. Only the codes show it.
#[test]
fn someone_in_the_middle_makes_the_codes_differ() {
    let [mut a, mut b, mut middle] = ["a", "b", "m"].map(Pool::for_tests);
    let (invite, waiting) = distance::invite(&mut a, *b"Bea         ", &mut Quiet).unwrap();
    let (fake, held) = distance::invite(&mut middle, *b"Bea         ", &mut Quiet).unwrap();
    let (from_b, ada) =
        distance::welcome(&mut b, &[], &fake, *b"Ada         ", &mut Quiet).unwrap();
    let (to_a, _) =
        distance::welcome(&mut middle, &[], &invite, *b"Ada         ", &mut Quiet).unwrap();
    distance::finish(&held, &from_b, &mut Quiet).unwrap();
    let bea = distance::finish(&waiting, &to_a, &mut Quiet).unwrap();
    assert_ne!(bea.code().unwrap(), ada.code().unwrap());
    // And nothing can be written before the codes were compared.
    let mut pair = Pair::with([bea, ada], [a, b]);
    for kind in [Kind::Text, Kind::Renew] {
        assert_eq!(
            pair.try_write(0, kind, b"secret"),
            Err(Refusal::CompareFirst)
        );
    }
}

#[test]
fn text_from_a_friend_who_was_not_checked_is_not_shown() {
    let mut pair = Pair::new("not checked");
    let letter = pair.write(0, b"trust me");
    pair.friends[1].checked = false;
    let before = pair.friends[1].to_bytes();
    assert_eq!(pair.open(1, &letter), Err(Refusal::CompareFirst));
    assert_eq!(pair.friends[1].to_bytes(), before);
}

#[test]
fn a_changed_invite_or_welcome_is_refused() {
    let [mut a, mut b] = ["a", "b"].map(Pool::for_tests);
    let (invite, waiting) = distance::invite(&mut a, *b"Bea         ", &mut Quiet).unwrap();
    // A changed name in the invite shows when the welcome is opened.
    let mut renamed = invite.clone();
    renamed[12] = b'L';
    let (welcome, _) = distance::welcome(&mut b, &[], &renamed, [0; 12], &mut Quiet).unwrap();
    let refused = distance::finish(&waiting, &welcome, &mut Quiet);
    assert_eq!(refused.unwrap_err(), Refusal::NotGenuine);
    let (welcome, _) = distance::welcome(&mut b, &[], &invite, [0; 12], &mut Quiet).unwrap();
    for at in (0..welcome.len())
        .step_by(43)
        .chain([12, 23, 24, welcome.len() - 1])
    {
        let mut bad = welcome.clone();
        bad[at] ^= 1;
        assert!(
            distance::finish(&waiting, &bad, &mut Quiet).is_err(),
            "byte {at}"
        );
    }
    distance::finish(&waiting, &welcome, &mut Quiet).unwrap();
}

// Test keys

#[test]
fn test_keys_and_real_ones_never_mix() {
    let mut pair = Pair::new("worlds");
    let mut real = real_player(3, 4000);
    // A real pool with a test friend.
    let (friend, vault) = (&mut pair.friends[0], &mut pair.vaults[0]);
    let refused = letter::write(friend, vault, &mut real, Kind::Text, b"");
    assert_eq!(refused, Err(Refusal::TestKey));
    let refused = renew::ask(friend, vault, &mut real, &mut Quiet);
    assert_eq!(refused, Err(Refusal::TestKey));
    // A test record in the real world.
    let record = friend.to_bytes();
    assert!(friend.id.starts_with(TEST_ID));
    let refused = Friend::from_bytes(World::Real, record.open());
    assert_eq!(refused.unwrap_err(), Refusal::TestKey);
    // Wiping the mark out of the flags is not enough.
    let mut bytes: [u8; RECORD] = *record.open();
    bytes[1] &= 0x7f;
    for world in [World::Real, World::Test] {
        let refused = Friend::from_bytes(world, &bytes);
        assert_eq!(refused.unwrap_err(), Refusal::TestKey);
    }
    // A test ASK at a real giver, and a test INVITE.
    let mut test = Pool::for_tests("x");
    let ask = meet::ask(&mut test, [0; 12]).unwrap();
    let refused = meet::give(&mut real, Path::Cable, &ask, [0; 12]);
    assert_eq!(refused.unwrap_err(), Refusal::TestKey);
    let (invite, _) = distance::invite(&mut test, [0; 12], &mut Quiet).unwrap();
    let refused = distance::welcome(&mut real, &[], &invite, [0; 12], &mut Quiet);
    assert_eq!(refused.unwrap_err(), Refusal::TestKey);
    // Real ones work among themselves, and are not marked.
    let ask = meet::ask(&mut real, [0; 12]).unwrap();
    let (give, mut friend) = meet::give(&mut real, Path::Cable, &ask, [0; 12]).unwrap();
    assert!(!friend.id.starts_with(TEST_ID) && !friend.test);
    let refused = meet::accept(&test, Path::Cable, &[], &give);
    assert_eq!(refused.unwrap_err(), Refusal::TestKey);
    let mut vault = super::runs::vault(&friend).unwrap();
    let letter = letter::write(&mut friend, &mut vault, &mut real, Kind::Text, b"");
    let letter = letter.unwrap();
    assert_eq!(letter[2] & 128, 0);
    assert_eq!(pair.open(1, &letter), Err(Refusal::TestKey));
}

// Chance

#[test]
fn no_key_without_enough_presses() {
    let mut pool = Pool::player();
    assert_eq!(
        pool.key::<32>(b"").unwrap_err(),
        Refusal::NeedPresses(FOR_KEYS)
    );
    assert_eq!(pool.salt::<16>(b""), Err(Refusal::NeedPresses(FOR_LETTERS)));
    // Bytes from an adapter are welcome, and count for nothing.
    pool.mix(&[0x5a; 4000]);
    pool.wake(&mut vec![9; 64], 0).unwrap();
    assert_eq!(
        pool.key::<32>(b"").unwrap_err(),
        Refusal::NeedPresses(FOR_KEYS)
    );
    assert!(meet::ask(&mut pool, [0; 12]).is_err());
    assert!(distance::invite(&mut pool, [0; 12], &mut Quiet).is_err());
    // Enough for letters is not enough for keys, and is used up in one go.
    play_keys(&mut pool, 1, 200);
    assert!(pool.ready_for_letters().is_ok());
    pool.salt::<16>(b"").unwrap();
    assert_eq!(
        pool.key::<32>(b"").unwrap_err(),
        Refusal::NeedPresses(FOR_KEYS)
    );
}

#[test]
fn a_letter_without_enough_presses_uses_no_number() {
    let mut pool = real_player(3, 4000);
    let ask = meet::ask(&mut pool, [0; 12]).unwrap();
    let (_, mut friend) = meet::give(&mut pool, Path::Cable, &ask, [0; 12]).unwrap();
    let mut store = vault(&friend).unwrap();
    let refused = letter::write(
        &mut friend,
        &mut store,
        &mut Pool::player(),
        Kind::Text,
        b"",
    );
    assert_eq!(refused, Err(Refusal::NeedPresses(FOR_LETTERS)));
    assert_eq!(friend.line.next, 1);
}

#[test]
fn presses_that_a_machine_makes_do_not_count() {
    // Turbo: the same gap each time. Then a gap that grows in step. Then presses too close.
    let same = |n: u16| (n.wrapping_mul(1000), n * 10);
    let growing = |n: u16| (n.wrapping_mul(n + 1).wrapping_mul(7), n * 10);
    let close = |n: u16| (n.wrapping_mul(n).wrapping_mul(977), n);
    for (name, source) in [
        ("same", &same as &dyn Fn(u16) -> (u16, u16)),
        ("growing", &growing),
        ("close", &close),
    ] {
        let mut pool = Pool::player();
        let mut counted = 0;
        for n in 0..300 {
            let (fine, frame) = source(n);
            counted += u32::from(pool.press(Press {
                key: 1,
                fine,
                frame,
            }));
        }
        assert!(counted <= 2, "{name}: {counted}");
        assert!(pool.ready_for_letters().is_err());
    }
}

#[test]
fn a_stuck_source_stops_everything() {
    // A player with enough presses, then a timer that stands still.
    let mut pool = real_player(4, 2000);
    pool.key::<32>(b"").unwrap();
    for n in 0..40 {
        pool.press(Press {
            key: 1,
            fine: n * 256,
            frame: 20_000 + n * 10,
        });
    }
    assert_eq!(pool.key::<32>(b"").unwrap_err(), Refusal::Stuck);
    assert_eq!(pool.salt::<16>(b""), Err(Refusal::Stuck));
}

/// A source with one value far too often, but never many in a row.
#[test]
fn a_lopsided_source_stops_everything() {
    let mut pool = Pool::player();
    let (mut dice, mut fine) = (Dice(6), 0u16);
    for n in 0..1100 {
        let gap = if n % 4 == 3 {
            dice.next() as u16
        } else {
            77 | (dice.next() as u16) << 8
        };
        fine = fine.wrapping_add(gap);
        pool.press(Press {
            key: 1,
            fine,
            frame: n * 10,
        });
    }
    assert_eq!(pool.ready_for_keys(), Err(Refusal::Stuck));
}

// Packets

#[test]
fn a_cut_or_impossible_piece_is_never_a_packet() {
    let packet = Packet {
        kind: Parcel::Letter,
        parcel: 7,
        piece: 1,
        pieces: 3,
        request: 2,
        data: vec![1; 32],
    };
    let good = packet.to_bytes();
    let find = |bytes: &[u8]| -> Vec<Packet> {
        let mut finder = Finder::default();
        bytes.iter().filter_map(|byte| finder.take(*byte)).collect()
    };
    for length in 0..good.len() {
        assert!(find(&good[..length]).is_empty());
        // The good one after a cut one is still found.
        let both = [&good[..length], &good, &good, &good, &good].concat();
        assert!(find(&both).len() >= 3, "{length}");
    }
    for bit in 0..8 * good.len() {
        let mut bad = good.clone();
        bad[bit / 8] ^= 1 << (bit % 8);
        assert!(find(&bad).is_empty(), "bit {bit}");
    }
}

#[test]
fn a_parcel_that_is_too_long_is_refused() {
    let (nes, amiga) = (by_name("nes").unwrap(), by_name("amiga").unwrap());
    for from in 0..2 {
        let mut link = Link::new(1, Faults::NONE, amiga, nes);
        if from == 1 {
            link = Link::new(1, Faults::NONE, nes, amiga);
        }
        assert!(link.load(from, Parcel::Letter, &[1; 2000]));
        assert_eq!(link.run(from, &mut Quiet), Some(State::TooLong));
        assert!(link.side(1 - from).got.is_empty());
    }
    assert!(!Link::new(1, Faults::NONE, nes, nes).load(0, Parcel::Letter, &[0; 255 * 32]));
}

/// One byte more than the smaller machine can hold, which only the last piece shows.
#[test]
fn a_parcel_of_exactly_the_longest_size_fits() {
    let nes = by_name("nes").unwrap();
    for (more, want) in [(0, State::Done), (1, State::TooLong)] {
        let mut link = Link::new(1, Faults::NONE, nes, nes);
        link.load(0, Parcel::Play, &vec![1; nes.parcel - 4 + more]);
        assert_eq!(link.run(0, &mut Quiet), Some(want));
    }
}

/// Pieces of two parcels with one number, as after a reset in the middle of one.
#[test]
fn a_parcel_mixed_from_two_is_thrown_away() {
    let mut answerer = Answerer::new(2048);
    let mut request = 0;
    let mut send = |answerer: &mut Answerer, body: &[u8], piece: u8| {
        let whole = [body, &crc32(&[body]).to_le_bytes()].concat();
        request += 1;
        let packet = Packet {
            kind: Parcel::Play,
            parcel: 7,
            piece,
            pieces: 2,
            request,
            data: whole.chunks(8).nth(piece.into()).unwrap().to_vec(),
        };
        answerer.hear(packet).unwrap()
    };
    send(&mut answerer, b"old text", 0);
    let answer = send(&mut answerer, b"new text", 1);
    assert_eq!((answer.kind, answer.data), (Parcel::No, vec![AGAIN]));
    assert!(answerer.side.got.is_empty());
    for piece in [1, 0] {
        send(&mut answerer, b"new text", piece);
    }
    assert_eq!(answerer.side.got, [(Parcel::Play, b"new text".to_vec())]);
}

/// The number of a parcel has only 16 bits, so two parcels can have the same one.
#[test]
fn two_parcels_with_one_number_both_arrive() {
    let gb = by_name("gb").unwrap();
    let number = |n: u32| crc32(&[&n.to_le_bytes()]) as u16;
    let other = (1..).find(|n| number(*n) == number(0)).unwrap();
    let mut link = Link::new(1, Faults::NONE, gb, gb);
    for n in [0, other] {
        let body = n.to_le_bytes();
        let got = link.carry(0, Parcel::Letter, &body, &mut Quiet);
        assert_eq!(got.unwrap(), [body]);
    }
}
