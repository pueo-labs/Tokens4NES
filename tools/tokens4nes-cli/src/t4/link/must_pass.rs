//! What has to work: letters, renewal, friends at a distance, bad wires and power cuts.

use super::bytes::{Notes, Quiet, Written, crc32, take};
use super::carry::{Answerer, Asker, Outgoing, State};
use super::chacha::{Job, TAG};
use super::friend::{Friend, SKIP, SLOT, Store, Vault, World};
use super::hpke::{self, Known};
use super::known_bad::{Pair, real_player};
use super::letter::{self, Kind, LONGEST, OVERHEAD, Opening, SLICE, Writing};
use super::packet::{self, Greeting, Kind as Parcel, LONGEST as LONGEST_PACKET, Packet};
use super::random::{APART, FOR_KEYS, FOR_LETTERS, Pool, Press, SEED};
use super::wire::{Dice, Faults, Link, SPEEDS, by_name};
use super::{command, distance, keccak, renew, xwing};
use std::collections::HashMap;
use std::path::Path;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

#[test]
fn recorded_runs_and_shared_files_are_current() {
    command::recorded(root(), &[]).unwrap();
    command::sums(root(), &[]).unwrap();
}

#[test]
fn letters_of_every_length_arrive_both_ways() {
    let mut pair = Pair::new("lengths");
    for length in [0, 1, 58, 59, 60, 63, 64, 65, 123, 124, 500, LONGEST] {
        let text = vec![length as u8; length];
        for from in 0..2 {
            let letter = pair.write(from, &text);
            assert_eq!(letter.len(), length + OVERHEAD);
            let opened = pair.open(1 - from, &letter).unwrap();
            assert_eq!((opened.kind, opened.text), (Kind::Text, text.clone()));
        }
    }
    assert!(pair.friends.iter().all(|friend| friend.proven));
}

/// The layout of docs/sealed-messages.md, byte by byte.
#[test]
fn a_letter_opens_by_hand_from_the_written_layout() {
    let mut pair = Pair::new("by hand");
    let letter = pair.write(0, b"Hi");
    let secret = pair.friends[0].line.secret.copy();
    let (header, rest) = letter.split_at(34);
    let (hidden, tag) = rest.split_at(rest.len() - 16);
    // KMAC256 as cSHAKE256, from SP 800-185: two full blocks, then the context and the length.
    let mut names = b"\x01\x88\x01\x20KMAC\x01\x48t4-letter".to_vec();
    names.resize(136, 0);
    let mut key_block = b"\x01\x88\x02\x02\x00".to_vec();
    key_block.extend(secret.open());
    key_block.resize(136, 0);
    let mut last = [header, b"\x01\x60\x02\x04"].concat();
    last.resize(136, 0);
    last[135] |= 0x80;
    let mut lanes = [0u64; 25];
    for block in [names, key_block, last] {
        for (lane, bytes) in lanes.iter_mut().zip(block.as_chunks().0) {
            *lane ^= u64::from_le_bytes(*bytes);
        }
        keccak::permute(&mut lanes, &mut Quiet);
    }
    let both: Vec<u8> = lanes.iter().flat_map(|lane| lane.to_le_bytes()).collect();
    let (key, nonce) = (take(&both, 0), take(&both, 32));
    let job = Job::open(&key, &nonce, header, hidden.to_vec(), take(tag, 0));
    assert_eq!(job.finish().unwrap().0, b"\0\0\0\0\0Hi");
    assert_eq!(header[..4], [1, 1, 128, 1]);
    assert_eq!(header[12..18], [0, 0, 1, 0, 0, 0]);
}

#[test]
fn letters_may_come_in_another_order() {
    let mut pair = Pair::new("order");
    let letters: Vec<_> = (0..32).map(|n| pair.write(0, &[n])).collect();
    for n in (0..32).rev() {
        assert_eq!(pair.open(1, &letters[n]).unwrap().text, [n as u8]);
    }
}

#[test]
fn a_letter_is_made_and_opened_in_small_slices() {
    let mut pair = Pair::new("slices");
    let text = [5; 1000];
    let [friend, _] = &mut pair.friends;
    let pool = &mut pair.pools[0];
    let mut writing = Writing::begin(friend, &mut pair.vaults[0], pool, Kind::Text, &text).unwrap();
    let mut steps = 1;
    let letter = loop {
        if let Some(letter) = writing.step(pool, &mut Quiet).unwrap() {
            break letter;
        }
        steps += 1;
    };
    let blocks = (text.len() + 5).div_ceil(SLICE);
    assert!(steps >= 2 * blocks, "{steps}");

    let friend = &mut pair.friends[1];
    let mut opening = Opening::begin(friend, &letter).unwrap();
    let mut steps = 1;
    while !opening.step().unwrap() {
        steps += 1;
    }
    assert!(steps >= 2 * blocks, "{steps}");
    assert_eq!(opening.finish(friend).unwrap().text, text);
}

#[test]
fn the_friendship_survives_its_save() {
    let mut pair = Pair::new("save");
    let letter = pair.write(0, b"one");
    pair.open(1, &letter).unwrap();
    for from in 0..2 {
        let friend = &pair.friends[from];
        pair.vaults[from].keep(friend).unwrap();
        let save = pair.vaults[from].store.clone();
        let (_, again) = Vault::open(save, World::Test).unwrap();
        assert_eq!(again.to_bytes(), friend.to_bytes());
    }
}

// Renewal

#[test]
fn a_renewal_gives_a_new_secret_and_drops_the_old_one() {
    let mut pair = Pair::proven("renewal");
    let old = pair.friends[0].line.secret.copy();
    let late = pair.write(1, b"written before, comes after");
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    let mid = pair.write(1, b"still the old secret");
    pair.finish(0, &answer).unwrap();
    let new = pair.friends[0].line.secret.copy();
    assert_ne!(old, new);
    // Letters in flight with the old secret still open.
    assert_eq!(
        pair.open(0, &late).unwrap().text,
        b"written before, comes after"
    );
    assert_eq!(pair.open(0, &mid).unwrap().text, b"still the old secret");
    let hello = pair.write(0, b"");
    assert!(pair.open(1, &hello).unwrap().old_secret_gone);
    pair.vaults[1].keep_both(&pair.friends[1]).unwrap();
    let back = pair.write(1, b"new");
    assert!(pair.open(0, &back).unwrap().old_secret_gone);
    pair.vaults[0].keep_both(&pair.friends[0]).unwrap();
    for (friend, vault) in pair.friends.iter().zip(&pair.vaults) {
        assert_eq!(
            (friend.line.epoch, friend.line.secret.copy()),
            (1, new.copy())
        );
        assert!(friend.spare.is_none() && friend.asked.is_none());
        let save = &vault.store;
        assert!(
            !save.windows(64).any(|bytes| bytes == old.open()),
            "the old secret is in the save"
        );
        assert!(save.windows(64).any(|bytes| bytes == new.open()));
    }
    // And once more, now from the other side.
    let asked = pair.ask(1);
    let answer = pair.answer(0, &asked).unwrap();
    pair.finish(1, &answer).unwrap();
    assert_eq!(pair.friends[1].line.epoch, 2);
}

#[test]
fn a_lost_answer_can_be_asked_for_again() {
    let mut pair = Pair::proven("lost answer");
    let asked = pair.ask(0);
    let lost = pair.answer(1, &asked).unwrap();
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    assert!(pair.finish(0, &lost).is_err());
    pair.finish(0, &answer).unwrap();
    let hello = pair.write(0, b"");
    assert!(pair.open(1, &hello).unwrap().old_secret_gone);
}

/// Every step is in the save before its message leaves.
#[test]
fn a_restart_between_the_steps_of_a_renewal_loses_nothing() {
    let mut pair = Pair::proven("restart");
    let restart = |pair: &mut Pair, at: usize| {
        pair.restart(at, pair.vaults[at].store.clone());
    };
    let asked = pair.ask(0);
    restart(&mut pair, 0);
    let answer = pair.answer(1, &asked).unwrap();
    restart(&mut pair, 1);
    pair.finish(0, &answer).unwrap();
    restart(&mut pair, 0);
    let hello = pair.write(0, b"");
    assert!(pair.open(1, &hello).unwrap().old_secret_gone);
}

#[test]
fn when_both_ask_at_once_the_giver_goes_first() {
    let mut pair = Pair::proven("both ask");
    let (by_giver, by_taker) = (pair.ask(0), pair.ask(1));
    assert!(pair.answer(0, &by_taker).is_err());
    let answer = pair.answer(1, &by_giver).unwrap();
    pair.finish(0, &answer).unwrap();
    let hello = pair.write(0, b"");
    pair.open(1, &hello).unwrap();
    assert_eq!(pair.friends[0].line.secret, pair.friends[1].line.secret);
}

/// No official vector has PSK mode with SHAKE256. This builds the input of the key schedule
/// byte by byte from the text of the drafts.
#[test]
fn psk_mode_follows_the_text_of_the_draft() {
    let (psk, id, info) = ([0xa1; 64], [0xb2; 8], [0xc3; 14]);
    let public = xwing::public_key(&[7; 32], &mut Quiet);
    let known = Known { psk: &psk, id: &id };
    let mut notes = Written::default();
    hpke::send(&public, &[9; 64], &info, known, &mut notes).unwrap();
    let find = |name| &notes.0.iter().find(|note| note.0 == name).unwrap().1;
    let mut input = vec![0, 64];
    input.extend(psk);
    input.extend([0, 32]);
    input.extend(find("X-Wing secret"));
    input.extend(b"HPKE-v1HPKE\x64\x7a\x00\x11\x00\x03\x00\x06secret\x00\x6c");
    input.extend([1, 0, 8]);
    input.extend(id);
    input.extend([0, 14]);
    input.extend(info);
    let mut want = [0; 108];
    keccak::shake256(&[&input], &mut want);
    let names = ["HPKE key", "HPKE base nonce", "HPKE exporter secret"];
    assert_eq!(names.map(find).map(Vec::as_slice).concat(), want);
}

// At a distance

#[test]
fn friends_at_a_distance_compare_a_code_first() {
    let mut pools = [Pool::for_tests("far one"), Pool::for_tests("far two")];
    let (invite, waiting) = distance::invite(&mut pools[0], *b"Bea         ", &mut Quiet).unwrap();
    assert_eq!(invite.len(), distance::INVITE);
    let (welcome, ada) =
        distance::welcome(&mut pools[1], &[], &invite, *b"Ada         ", &mut Quiet).unwrap();
    assert_eq!(welcome.len(), distance::WELCOME);
    let bea = distance::finish(&waiting, &welcome, &mut Quiet).unwrap();
    assert_eq!((&ada.name, &bea.name), (b"Bea         ", b"Ada         "));
    assert_eq!(ada.code(), bea.code());
    assert_eq!(ada.code().unwrap().len(), 24);
    let mut pair = Pair::with([bea, ada], pools);
    let hello = pair.try_write(0, Kind::Hello, b"").unwrap();
    pair.open(1, &hello).unwrap();
    pair.friends
        .iter_mut()
        .for_each(|friend| friend.checked = true);
    let letter = pair.write(1, b"It is you.");
    assert_eq!(pair.open(0, &letter).unwrap().text, b"It is you.");
}

// Wires

#[test]
fn packets_fit_every_known_adapter() {
    const { assert!(LONGEST_PACKET <= 127) }
    assert!(SPEEDS.iter().all(|speed| speed.data <= packet::MOST_DATA));
}

/// Notes that only remember the longest packet.
struct Longest(usize);

impl Notes for Longest {
    fn note(&mut self, _: &str, bytes: impl FnOnce() -> Vec<u8>) {
        self.0 = self.0.max(bytes().len());
    }
}

#[test]
fn parcels_cross_bad_wires_once_and_whole() {
    let mut longest = Longest(0);
    for (n, a) in SPEEDS.iter().enumerate() {
        for (m, b) in SPEEDS.iter().enumerate() {
            for seed in 0..2 {
                let mut link = Link::new(seed * 97 + (n * 6 + m) as u64, Faults::all(100), a, b);
                let mut dice = Dice(seed);
                for turn in 0..4 {
                    let from = turn % 2;
                    let length = dice.below(a.parcel.min(b.parcel) as u64 - 4) as usize;
                    let body: Vec<u8> = (0..length).map(|_| dice.next() as u8).collect();
                    let mut got = None;
                    link.load(from, Parcel::Letter, &body);
                    while got.is_none() {
                        got = link.run(from, &mut longest);
                        link.asker.resume();
                    }
                    assert_eq!(got, Some(State::Done));
                    let got = std::mem::take(&mut link.side(1 - from).got);
                    assert_eq!(
                        got,
                        [(Parcel::Letter, body)],
                        "{} {} {seed}",
                        a.name,
                        b.name
                    );
                }
            }
        }
    }
    assert_eq!(longest.0, LONGEST_PACKET);
}

#[test]
fn play_works_with_no_secret_at_all() {
    let (nes, gb) = (by_name("nes").unwrap(), by_name("gb").unwrap());
    let mut link = Link::new(3, Faults::all(50), nes, gb);
    // The same move twice is two parcels, because the turn is in it.
    for turn in 1..=4 {
        let body = packet::play(turn, b"pass");
        let got = link.carry(usize::from(turn) % 2, Parcel::Play, &body, &mut Quiet);
        assert_eq!(got.unwrap(), [body]);
    }
    let [a, b] = [nes, gb].map(|speed| Greeting {
        machine: speed.machine,
        data: speed.data as u8,
        parcel: speed.parcel as u16,
    });
    assert_eq!(a.agree(b), (32, 512));
}

#[test]
fn a_pulled_cable_pauses_and_then_goes_on() {
    let gb = by_name("gb").unwrap();
    let body = vec![3; 1500];
    let sent = |link: &Link| link.wires[0].sent + link.wires[1].sent;
    for from in 0..2 {
        let mut whole = Link::new(8, Faults::NONE, gb, gb);
        whole
            .carry(from, Parcel::Letter, &body, &mut Quiet)
            .unwrap();
        let mut link = Link::new(8, Faults::NONE, gb, gb);
        assert!(link.load(from, Parcel::Letter, &body));
        while link.now < whole.now / 2 {
            link.step(&mut Quiet);
        }
        link.wires.iter_mut().for_each(|wire| wire.unplugged = true);
        assert_eq!(link.run(from, &mut Quiet), None, "it has to pause");
        let before = sent(&link);
        link.wires
            .iter_mut()
            .for_each(|wire| wire.unplugged = false);
        link.asker.resume();
        assert_eq!(link.run(from, &mut Quiet), Some(State::Done));
        assert_eq!(link.side(1 - from).got, [(Parcel::Letter, body.clone())]);
        let (after, all) = (sent(&link) - before, sent(&whole));
        assert!(
            after < all * 6 / 10,
            "{after} of {all}: old pieces were sent again"
        );
    }
}

#[test]
fn a_repeated_request_gets_the_same_answer_and_no_second_effect() {
    let mut answerer = Answerer::new(2048);
    let body = packet::play(1, b"castle");
    let sum = crc32(&[&body]);
    let request = Packet {
        kind: Parcel::Play,
        parcel: sum as u16,
        piece: 0,
        pieces: 1,
        request: 9,
        data: [&body[..], &sum.to_le_bytes()].concat(),
    };
    let first = answerer.hear(request.clone()).unwrap();
    assert_eq!(first.request, 9);
    for _ in 0..3 {
        assert_eq!(answerer.hear(request.clone()).unwrap(), first);
    }
    // The same parcel in a later request is not new either.
    answerer
        .hear(Packet {
            request: 10,
            ..request
        })
        .unwrap();
    assert_eq!(answerer.side.got.len(), 1);
}

/// A late answer to an older request must not pass for the answer to this one.
#[test]
fn an_answer_to_another_request_changes_nothing() {
    let mut asker = Asker::new(2048, 100);
    asker.side.out = Outgoing::new(Parcel::Play, b"move", 32);
    let request = asker.step(0).unwrap();
    let answer = |number| Packet {
        kind: Parcel::Have,
        piece: 0,
        pieces: 1,
        request: number,
        data: [&crc32(&[b"move"]).to_le_bytes()[..], &[1]].concat(),
        parcel: request.parcel,
    };
    asker.hear(answer(request.request.wrapping_sub(1)));
    assert_eq!(asker.side.out.as_ref().unwrap().state, State::Sending);
    assert_eq!(
        asker.step(100),
        Some(request.clone()),
        "the same bytes again"
    );
    asker.hear(answer(request.request));
    assert_eq!(asker.side.out.as_ref().unwrap().state, State::Done);
}

/// The answer is kept, not worked out again. Something may have changed in between.
#[test]
fn a_repeated_question_gets_the_answer_of_the_first() {
    let mut answerer = Answerer::new(2048);
    let want = |request| Packet {
        kind: Parcel::Want,
        parcel: 0,
        piece: 0,
        pieces: 1,
        request,
        data: Vec::new(),
    };
    assert_eq!(answerer.hear(want(5)).unwrap().kind, Parcel::Nothing);
    answerer.side.out = Outgoing::new(Parcel::Play, b"new", 32);
    assert_eq!(answerer.hear(want(5)).unwrap().kind, Parcel::Nothing);
    assert_eq!(answerer.hear(want(6)).unwrap().kind, Parcel::Play);
}

// Chance

#[test]
fn a_real_player_reaches_the_two_gates() {
    let mut pool = Pool::player();
    let mut dice = Dice(5);
    let mut counted = 0;
    let mut press = |pool: &mut Pool, n: u16| {
        pool.press(Press {
            key: 1,
            fine: dice.next() as u16,
            frame: n * 2 * APART,
        })
    };
    for n in 0..2000 {
        assert_eq!(pool.ready_for_letters().is_ok(), counted >= FOR_LETTERS);
        assert_eq!(
            pool.ready_for_keys().is_ok(),
            counted >= FOR_KEYS,
            "{counted}"
        );
        counted += u32::from(press(&mut pool, n));
    }
    pool.key::<32>(b"").unwrap();
    assert!(!pool.is_test());
}

/// The cutoff for the adaptive proportion test, from the formula of SP 800-90B, 4.4.2.
#[test]
fn the_health_cutoff_is_the_published_one() {
    // The chance of at least `cutoff` equal samples among 512 fair ones, in logarithms.
    let choose = |k: u32| -> f64 {
        (1..=k)
            .map(|i| f64::from(512 - k + i).log2() - f64::from(i).log2())
            .sum()
    };
    let tail = |from: u32| -> f64 { (from..=512).map(|k| (choose(k) - 512.0).exp2()).sum() };
    let limit = (-20f64).exp2();
    // CRITBINOM gives the smallest count that is exceeded less often than the limit.
    let critical = (0..512).find(|k| tail(k + 1) <= limit).unwrap();
    assert_eq!(super::random::SAME_IN_WINDOW, critical + 1);
    assert_eq!(super::random::SAME_IN_A_ROW, 1 + 20);
}

#[test]
fn a_saved_seed_is_replaced_before_it_is_used() {
    let mut store = vec![0; SEED];
    real_player(1, 2000).rest(&mut store, 0).unwrap();
    let first = store.clone();
    assert_ne!(first, [0; SEED]);
    let mut pool = Pool::player();
    pool.wake(&mut store, 0).unwrap();
    assert_ne!(store, first);
    assert_eq!(
        pool.ready_for_letters().unwrap_err().to_string(),
        "Not enough chance gathered. 64 more key presses."
    );
}

#[test]
fn a_saved_seed_and_an_adapter_change_the_keys() {
    let key = |seed: u8, extra: &[u8]| {
        let mut pool = Pool::player();
        pool.wake(&mut vec![seed; SEED], 0).unwrap();
        pool.mix(extra);
        super::known_bad::play_keys(&mut pool, 1, 2000);
        pool.key::<32>(b"").unwrap()
    };
    assert_eq!(key(1, b"a"), key(1, b"a"));
    assert_ne!(key(1, b"a"), key(2, b"a"));
    assert_ne!(key(1, b"a"), key(1, b"b"));
}

// Power

/// A save whose power fails after some bytes.
pub struct Failing {
    pub bytes: Vec<u8>,
    pub left: usize,
}

impl Store for Failing {
    fn read(&self, at: usize, out: &mut [u8]) {
        self.bytes.read(at, out);
    }
    fn write(&mut self, at: usize, bytes: &[u8]) {
        let count = bytes.len().min(self.left);
        self.left -= count;
        self.bytes.write(at, &bytes[..count]);
    }
}

/// Two letters with the same header have the same key and nonce.
#[derive(Default)]
struct Seen(HashMap<Vec<u8>, Vec<u8>>, HashMap<(u16, u32), Vec<u8>>);

impl Seen {
    fn add(&mut self, letter: &[u8], what: &str) {
        let old = self
            .0
            .insert(letter[..letter::HEADER].to_vec(), letter.to_vec());
        assert!(
            old.is_none_or(|old| old == letter),
            "a nonce came twice: {what}"
        );
    }
    fn add_new_number(&mut self, letter: &[u8], what: &str) {
        self.add(letter, what);
        let number = (
            u16::from_le_bytes(take(letter, 12)),
            u32::from_le_bytes(take(letter, 14)),
        );
        let old = self.1.insert(number, letter.to_vec());
        assert!(old.is_none(), "a number came twice: {what}");
    }
}

#[test]
fn a_power_cut_at_any_byte_never_repeats_a_number() {
    let mut pair = Pair::new("power");
    for turn in 0..2 {
        // Both places in the save get their turn to be the one that breaks.
        for left in 0..=SLOT {
            let mut seen = Seen::default();
            seen.add_new_number(&pair.write(0, b"before"), "before");
            if turn == 1 {
                seen.add_new_number(&pair.write(0, b"before too"), "before");
            }
            let bytes = pair.vaults[0].store.clone();
            let left_now = Failing {
                bytes,
                left: usize::MAX,
            };
            let (mut failing, mut friend) = Vault::open(left_now, World::Test).unwrap();
            failing.store.left = left;
            let mut pool = Pool::for_tests("the same chance every time");
            let cut = letter::write(&mut friend, &mut failing, &mut pool, Kind::Text, b"cut");
            assert_eq!(cut.is_ok(), left == SLOT);
            if let Ok(letter) = &cut {
                seen.add_new_number(letter, "cut");
            }
            // Power comes back.
            let (mut again, mut friend) = Vault::open(failing.store.bytes, World::Test).unwrap();
            let mut pool = Pool::for_tests("the same chance every time");
            for text in [b"after one", b"after two"] {
                let letter = letter::write(&mut friend, &mut again, &mut pool, Kind::Text, text);
                let letter = letter.unwrap();
                seen.add_new_number(&letter, &format!("after a cut at {left}"));
                pair.open(1, &letter).unwrap();
            }
            (pair.vaults[0], pair.friends[0]) = (again, friend);
        }
    }
}

#[test]
fn a_damaged_copy_makes_the_numbers_jump() {
    for at in 0..2 {
        let mut pair = Pair::new("damaged copy");
        let sent: Vec<_> = (0..4).map(|n| pair.write(0, &[n])).collect();
        pair.vaults[0].store[at * SLOT + 50] ^= 4;
        let save = pair.vaults[0].store.clone();
        let (_, mut friend) = Vault::open(save, World::Test).unwrap();
        let last = u32::from_le_bytes(take(sent.last().unwrap(), 14));
        assert!(friend.line.next > last, "{} after {last}", friend.line.next);
        assert!(friend.line.next <= last + 1 + SKIP);
        pair.friends[0] = Friend::from_bytes(World::Test, friend.to_bytes().open()).unwrap();
        friend.line.next = 0;
        let letter = pair.write(0, b"on we go");
        pair.open(1, &letter).unwrap();
    }
}

#[test]
fn a_cut_during_a_renewal_keeps_both_friends_together() {
    for left in (0..2 * SLOT).step_by(95).chain([SLOT - 1, SLOT, 2 * SLOT]) {
        let mut pair = Pair::proven("renewal cut");
        let asked = pair.ask(0);
        let answer = pair.answer(1, &asked).unwrap();
        let bytes = pair.vaults[0].store.clone();
        let whole = Failing {
            bytes,
            left: usize::MAX,
        };
        let (mut failing, mut friend) = Vault::open(whole, World::Test).unwrap();
        failing.store.left = left;
        let done = renew::finish(&mut friend, &mut failing, &answer, &mut Quiet);
        assert_eq!(done.is_ok(), left >= 2 * SLOT);
        pair.restart(0, failing.store.bytes);
        // Before the switch was saved, the same answer still works.
        if pair.friends[0].line.epoch == 0 {
            pair.finish(0, &answer).unwrap();
        }
        let hello = pair.write(0, b"");
        pair.open(1, &hello).unwrap();
        let back = pair.write(1, b"together");
        assert_eq!(pair.open(0, &back).unwrap().text, b"together");
    }
}

/// The worst case: the whole machine goes back, save, memory and chance.
#[test]
fn a_machine_put_back_exactly_still_uses_no_nonce_twice() {
    let mut seen = Seen::default();
    let mut letters = Vec::new();
    for text in [b"yes", b"no ", b"yes"] {
        let mut pair = Pair::new("put back");
        for body in [text, b"and"] {
            let letter = pair.write(0, body);
            seen.add(&letter, "put back");
            letters.push(letter);
        }
    }
    assert_eq!(
        letters[0], letters[4],
        "the same letter again shows nothing new"
    );
    assert_ne!(
        letters[0][18..34],
        letters[2][18..34],
        "another text needs another salt"
    );
}

#[test]
fn nothing_is_shown_before_the_tag_is_checked() {
    let (key, nonce) = ([1; 32], [2; 12]);
    let (hidden, tag) = Job::seal(&key, &nonce, b"", vec![b'a'; 200])
        .finish()
        .unwrap();
    let wrong: [u8; TAG] = tag.map(|byte| byte ^ 1);
    for (tag, good) in [(tag, true), (wrong, false)] {
        let mut job = Job::open(&key, &nonce, b"", hidden.clone(), tag);
        for _ in 0..4 {
            assert!(!job.step().unwrap());
            assert_eq!(job.held(), hidden, "shown too early");
        }
        assert_eq!(job.step().is_ok(), good);
        assert_eq!(job.held() == [0; 200], !good, "left in memory");
        assert_eq!(job.held()[..64] == [b'a'; 64], good);
    }
}

#[test]
fn show_runs() {
    command::run(&["show".into()]).unwrap();
    assert!(command::run(&["nonsense".into()]).is_err());
}
