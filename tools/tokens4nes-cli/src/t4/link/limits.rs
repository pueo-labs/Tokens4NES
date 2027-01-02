//! More of what has to be refused or kept, most of it found missing by a review.

use super::bytes::{Notes, Quiet, Refusal, Written, crc32};
use super::carry::{Answerer, Asker, HOLD, Outgoing, REMEMBER, State, TOO_LONG};
use super::friend::{Friend, Line, RECORD, Renewal, SLOT, Store, TEST_ID, Vault, World};
use super::keccak::{Kmac, shake256};
use super::known_bad::{Pair, real_player};
use super::letter::{self, Kind, Opened, Opening, Writing};
use super::meet::{self, Path};
use super::must_pass::Failing;
use super::packet::{Kind as Parcel, Packet};
use super::random::{APART, EARLIER, FOR_KEYS, NEAR, Pool, Press, SAME_IN_A_ROW};
use super::runs::{met, vault};
use super::wire::{Dice, Faults, Link, by_name};
use super::{distance, renew};

/// Seal without asking whether it is allowed, as a friend with a changed program could.
fn forced(
    pair: &mut Pair,
    from: usize,
    kind: Kind,
    text: &[u8],
    notes: &mut impl Notes,
) -> Vec<u8> {
    let mut writing = Writing::recorded(&mut pair.friends[from], kind, text);
    loop {
        if let Some(letter) = writing.step(&mut pair.pools[from], notes).unwrap() {
            return letter;
        }
    }
}

// Before the codes were compared

#[test]
fn a_hello_never_carries_text() {
    for mut pair in [Pair::far("loud hello"), Pair::new("loud hello")] {
        let checked = pair.friends[0].checked;
        let refused = pair.try_write(0, Kind::Hello, b"x");
        assert_eq!(refused, Err(Refusal::Shape), "checked: {checked}");
        assert_eq!(pair.friends[0].line.next, 1);
        let before = pair.friends[1].to_bytes();
        let loud = forced(&mut pair, 0, Kind::Hello, b"x", &mut Quiet);
        assert_eq!(pair.open(1, &loud), Err(Refusal::Shape));
        assert_eq!(pair.friends[1].to_bytes(), before);
        let quiet = pair.try_write(0, Kind::Hello, b"").unwrap();
        assert_eq!(pair.open(1, &quiet).unwrap().text, b"");
    }
}

#[test]
fn a_restart_does_not_confirm_a_friend() {
    let mut pair = Pair::far("unconfirmed");
    for confirmed in [false, true] {
        pair.friends[0].checked = confirmed;
        pair.vaults[0].keep_both(&pair.friends[0]).unwrap();
        pair.restart(0, pair.vaults[0].store.clone());
        assert_eq!(pair.friends[0].checked, confirmed);
        assert_eq!(pair.try_write(0, Kind::Text, b"now").is_ok(), confirmed);
    }
}

#[test]
fn the_number_of_a_friendship_we_have_is_refused() {
    let pair = Pair::new("known number");
    let known = [[9; 8], pair.friends[1].id];
    let mut pool = Pool::for_tests("stranger");
    let (mut invite, _) = distance::invite(&mut pool, [0; 12], &mut Quiet).unwrap();
    distance::welcome(&mut pool, &known, &invite, [0; 12], &mut Quiet).unwrap();
    invite[4..12].copy_from_slice(&known[1]);
    let taken = distance::welcome(&mut pool, &known, &invite, [0; 12], &mut Quiet);
    assert_eq!(taken.unwrap_err(), Refusal::Taken);
    let ask = meet::ask(&mut pool, [0; 12]).unwrap();
    let (mut give, _) = meet::give(&mut pool, Path::Cable, &ask, [0; 12]).unwrap();
    meet::accept(&pool, Path::Cable, &known, &give).unwrap();
    give[4..12].copy_from_slice(&known[1]);
    let taken = meet::accept(&pool, Path::Cable, &known, &give);
    assert_eq!(taken.unwrap_err(), Refusal::Taken);
}

#[test]
fn a_real_message_with_a_test_number_is_refused() {
    let mut real = real_player(8, 4000);
    let (mut invite, _) = distance::invite(&mut real, [0; 12], &mut Quiet).unwrap();
    invite[4..8].copy_from_slice(TEST_ID);
    let refused = distance::welcome(&mut real, &[], &invite, [0; 12], &mut Quiet);
    assert_eq!(refused.unwrap_err(), Refusal::TestKey);
    let ask = meet::ask(&mut real, [0; 12]).unwrap();
    let (mut give, _) = meet::give(&mut real, Path::Cable, &ask, [0; 12]).unwrap();
    give[4..8].copy_from_slice(TEST_ID);
    let refused = meet::accept(&real, Path::Cable, &[], &give);
    assert_eq!(refused.unwrap_err(), Refusal::TestKey);
}

/// A machine that was put back answers two different people. The private half it makes up must
/// not be the same for both.
#[test]
fn a_machine_put_back_answers_two_people_with_two_keys() {
    let sent = |who: &str| {
        let (mut invite, _) =
            distance::invite(&mut Pool::for_tests(who), [0; 12], &mut Quiet).unwrap();
        // Even when the second one copies the public number.
        invite[4..12].copy_from_slice(b"TESTsame");
        let mut pool = Pool::for_tests("put back");
        let (welcome, _) = distance::welcome(&mut pool, &[], &invite, [0; 12], &mut Quiet).unwrap();
        welcome[24 + 1088..24 + 1120].to_vec()
    };
    assert_eq!(sent("Ada"), sent("Ada"));
    assert_ne!(sent("Ada"), sent("Cy"));
    let (id, one, two) = (b"TESTsame", [1; 1216], [2; 1216]);
    assert_ne!(renew::for_key(id, &one), renew::for_key(id, &two));
}

/// Two public keys that differ only at the end, in the X25519 half.
#[test]
fn the_whole_public_key_goes_into_the_fresh_key() {
    let id = b"TESTsame";
    for at in [0, 31, 32, 1183, 1184, 1215] {
        let mut other = [1; 1216];
        other[at] = 2;
        assert_ne!(
            renew::for_key(id, &[1; 1216]),
            renew::for_key(id, &other),
            "byte {at}"
        );
    }
    // The private X25519 half shows in what is sent, just before the tag.
    let half = |sent: &[u8]| sent[sent.len() - 48..sent.len() - 16].to_vec();
    let welcome = |change: u8| {
        let mut pool = Pool::for_tests("end");
        let (mut invite, _) = distance::invite(&mut pool, [0; 12], &mut Quiet).unwrap();
        *invite.last_mut().unwrap() ^= change;
        let sent = distance::welcome(&mut pool, &[], &invite, [0; 12], &mut Quiet);
        half(&sent.unwrap().0)
    };
    assert_eq!(welcome(0), welcome(0));
    assert_ne!(welcome(0), welcome(1));
    let answer = |change: u8| {
        let mut pair = Pair::proven("end");
        let mut asked = pair.ask(0);
        *asked.text.last_mut().unwrap() ^= change;
        half(&pair.answer(1, &asked).unwrap())
    };
    assert_eq!(answer(0), answer(0));
    assert_ne!(answer(0), answer(1));
}

// Renewal

/// The relay turns two requests around. Answering the older one second would replace the
/// secret that the friend switches to.
#[test]
fn an_older_request_is_never_answered() {
    let mut pair = Pair::proven("turned around");
    let (older, newer) = (pair.ask_letter(0), pair.ask_letter(0));
    let newer = pair.open(1, &newer).unwrap();
    let answer = pair.answer(1, &newer).unwrap();
    // The number is in the save, so a restart does not forget it.
    pair.restart(1, pair.vaults[1].store.clone());
    let older = pair.open(1, &older).unwrap();
    for asked in [&older, &newer] {
        assert_eq!(pair.answer(1, asked), Err(Refusal::NotNow));
    }
    pair.finish(0, &answer).unwrap();
    for from in [0, 1, 0] {
        let letter = pair.write(from, b"still friends");
        pair.open(1 - from, &letter).unwrap();
    }
    assert_eq!(pair.friends[0].line.secret, pair.friends[1].line.secret);
    // The next epoch counts from the start.
    let asked = pair.ask(0);
    pair.answer(1, &asked).unwrap();
}

/// The code and the secret for HPKE, from the formulas in docs/sealed-messages.md. Both take
/// the friendship and the epoch in.
#[test]
fn code_and_renewal_secret_follow_the_written_formulas() {
    let by_hand = |friend: &Friend, label: &[u8], out: &mut [u8]| {
        let mut kmac = Kmac::new(friend.line.secret.open(), label);
        kmac.absorb(&friend.id);
        kmac.absorb(&friend.line.epoch.to_le_bytes());
        kmac.finish(out);
    };
    let mut pair = Pair::proven("formulas");
    for epoch in [0, 0x0102] {
        pair.friends[1].line.epoch = epoch;
        let mut code = [0; 13];
        by_hand(&pair.friends[1], b"t4-code", &mut code);
        let bits = code
            .iter()
            .fold(0u128, |all, byte| all << 8 | u128::from(*byte))
            >> 4;
        let letters = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        let want = (0..20).map(|n| char::from(letters[(bits >> (95 - 5 * n)) as usize & 31]));
        let found = pair.friends[1].code().unwrap().replace(' ', "");
        assert_eq!(found, want.collect::<String>());
    }
    pair.friends[1].line.epoch = 0;
    let asked = pair.ask(0);
    let mut psk = [0; 64];
    by_hand(&pair.friends[1], b"t4-renew", &mut psk);
    let mut notes = Written::default();
    let (friend, vault) = (&mut pair.friends[1], &mut pair.vaults[1]);
    renew::answer(friend, vault, &mut pair.pools[1], &asked, &mut notes).unwrap();
    let find = |name| &notes.0.iter().find(|note| note.0 == name).unwrap().1;
    assert_eq!(find("pre-shared key for HPKE"), &psk);
    // And the new secret is one export of HPKE, with the exporter secret in front.
    let exporter = find("HPKE exporter secret");
    let mut input = exporter.clone();
    input.extend(b"HPKE-v1HPKE\x64\x7a\x00\x11\x00\x03\x00\x03sec\x00\x40t4-epoch");
    let mut secret = [0; 64];
    shake256(&[&input], &mut secret);
    assert_eq!(find("epoch secret"), &secret);
    assert_eq!(friend.spare.as_ref().unwrap().secret.open(), &secret);
}

/// Without the new secret the friend cannot be read any more. So it is in both copies, and one
/// bad byte in either does not matter.
#[test]
fn an_answer_is_in_both_copies_of_the_save() {
    let mut pair = Pair::proven("both copies");
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    pair.finish(0, &answer).unwrap();
    let hello = pair.try_write(0, Kind::Hello, b"").unwrap();
    for copy in 0..2 {
        let mut save = pair.vaults[1].store.clone();
        save[copy * SLOT + 50] ^= 1;
        pair.restart(1, save);
        assert!(pair.open(1, &hello).unwrap().old_secret_gone);
    }
}

#[test]
fn only_a_request_of_this_epoch_is_answered() {
    let mut pair = Pair::proven("wrong letter");
    let asked = pair.ask(0);
    for (kind, epoch) in [(Kind::Text, 0), (Kind::Hello, 0), (Kind::Renew, 1)] {
        let wrong = Opened {
            kind,
            epoch,
            text: asked.text.clone(),
            ..asked
        };
        assert_eq!(pair.answer(1, &wrong), Err(Refusal::NotNow));
    }
    pair.answer(1, &asked).unwrap();
}

/// A request that another friend sent must not use up a number here, or get an answer.
#[test]
fn a_request_of_another_friend_is_not_answered() {
    let (mut pair, mut other) = (Pair::proven("us"), Pair::proven("them"));
    let asked = other.ask(0);
    assert_eq!(asked.friend, other.friends[1].id);
    let before = pair.friends[1].to_bytes();
    assert_eq!(pair.answer(1, &asked), Err(Refusal::Stranger));
    assert_eq!(pair.friends[1].to_bytes(), before);
    other.answer(1, &asked).unwrap();
}

/// The asker's save goes back, and the numbers in between never arrived. New requests open but
/// are refused, until a letter of the friend has moved the numbers on.
#[test]
fn requests_work_again_after_a_letter_from_the_friend() {
    let mut pair = Pair::proven("asker back");
    pair.vaults[0].keep_both(&pair.friends[0]).unwrap();
    let save = pair.vaults[0].store.clone();
    for _ in 0..5 {
        pair.write(0, b"lost");
    }
    let asked = pair.ask(0);
    pair.answer(1, &asked).unwrap();
    pair.restart(0, save);
    pair.pools[0] = Pool::for_tests("another day");
    for _ in 0..2 {
        let asked = pair.ask(0);
        let refused = pair.answer(1, &asked).unwrap_err();
        assert_eq!(refused, Refusal::NotNow);
        assert!(
            refused
                .to_string()
                .contains("Get a letter from your friend")
        );
    }
    let letter = pair.write(1, b"try again");
    assert!(pair.open(0, &letter).unwrap().we_went_back);
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    pair.finish(0, &answer).unwrap();
}

#[test]
fn an_unfinished_renewal_lets_no_other_one_in() {
    let mut pair = Pair::proven("unfinished");
    let ask = |pair: &mut Pair, at: usize| {
        let (friend, vault) = (&mut pair.friends[at], &mut pair.vaults[at]);
        renew::ask(friend, vault, &mut pair.pools[at], &mut Quiet).map(|_| ())
    };
    let early = pair.ask(1);
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    // The one who answered holds a new secret that the friend may be using already.
    assert_eq!(pair.friends[1].renewal(), Renewal::Answered);
    assert_eq!(ask(&mut pair, 1), Err(Refusal::NotNow));
    pair.finish(0, &answer).unwrap();
    // The one who switched does not know yet that the friend can follow.
    assert_eq!(pair.friends[0].renewal(), Renewal::Switched);
    let before = pair.friends[0].to_bytes();
    assert_eq!(ask(&mut pair, 0), Err(Refusal::NotNow));
    assert_eq!(pair.answer(0, &early), Err(Refusal::NotNow));
    assert_eq!(pair.friends[0].to_bytes(), before);
}

#[test]
fn whoever_answers_forgets_their_own_request() {
    let mut pair = Pair::proven("both");
    pair.ask(1);
    let asked = pair.ask(0);
    assert!(pair.friends[1].asked.is_some());
    pair.answer(1, &asked).unwrap();
    assert!(pair.friends[1].asked.is_none());
    pair.restart(1, pair.vaults[1].store.clone());
    assert!(pair.friends[1].asked.is_none());
}

#[test]
fn a_real_pool_does_not_answer_a_test_friend() {
    let mut pair = Pair::proven("real answer");
    let asked = pair.ask(0);
    let before = pair.friends[1].to_bytes();
    let (friend, vault) = (&mut pair.friends[1], &mut pair.vaults[1]);
    let refused = renew::answer(friend, vault, &mut real_player(3, 4000), &asked, &mut Quiet);
    assert_eq!(refused, Err(Refusal::TestKey));
    assert_eq!(pair.friends[1].to_bytes(), before);
}

/// An opening that waits while the secret of its epoch is replaced.
#[test]
fn an_opening_belongs_to_the_secret_it_began_with() {
    let mut pair = Pair::proven("slow opening");
    let asked = pair.ask(0);
    let answer = pair.answer(1, &asked).unwrap();
    pair.finish(0, &answer).unwrap();
    let hello = pair.try_write(0, Kind::Hello, b"").unwrap();
    let opening = Opening::begin(&pair.friends[1], &hello).unwrap();
    let good = pair.friends[1]
        .spare
        .replace(Line::new(1, pair.friends[1].line.secret.copy()));
    let before = pair.friends[1].to_bytes();
    assert_eq!(
        opening.finish(&mut pair.friends[1]),
        Err(Refusal::OtherEpoch)
    );
    assert_eq!(pair.friends[1].to_bytes(), before);
    pair.friends[1].spare = good;
    assert!(pair.open(1, &hello).unwrap().old_secret_gone);
}

#[test]
fn a_renewal_says_how_far_it_is_and_shows_no_code() {
    let mut pair = Pair::proven("how far");
    let see = |pair: &Pair, want: [Renewal; 2]| {
        for (friend, want) in pair.friends.iter().zip(want) {
            assert_eq!(friend.renewal(), want);
            let code = friend.code();
            assert_eq!(code.is_ok(), want == Renewal::No);
            assert!(code.is_ok() || code == Err(Refusal::Renewing));
        }
    };
    see(&pair, [Renewal::No, Renewal::No]);
    let old = pair.friends[0].code();
    let asked = pair.ask(0);
    see(&pair, [Renewal::Asked, Renewal::No]);
    let answer = pair.answer(1, &asked).unwrap();
    see(&pair, [Renewal::Asked, Renewal::Answered]);
    pair.finish(0, &answer).unwrap();
    see(&pair, [Renewal::Switched, Renewal::Answered]);
    for (from, epoch, left) in [
        (1, 0, Renewal::Switched),
        (0, 1, Renewal::No),
        (1, 1, Renewal::No),
    ] {
        let letter = pair.write(from, b"which secret?");
        let opened = pair.open(1 - from, &letter).unwrap();
        assert_eq!((opened.epoch, opened.renewal), (epoch, left));
    }
    see(&pair, [Renewal::No, Renewal::No]);
    assert_eq!(pair.friends[0].code(), pair.friends[1].code());
    assert_ne!(pair.friends[0].code(), old);
}

/// Two limits that docs/sealed-messages.md states. If one of these fails, the page is wrong.
#[test]
fn what_a_renewal_does_not_protect() {
    let mut pair = Pair::proven("limits");
    let asked = pair.ask(0);
    let stolen = pair.vaults[0].store.clone();
    let answer = pair.answer(1, &asked).unwrap();
    pair.finish(0, &answer).unwrap();
    // The friend writes with the old secret until a letter with the new one arrives.
    let letter = pair.write(1, b"before the hello");
    assert_eq!(pair.open(0, &letter).unwrap().epoch, 0);
    // A save copied after the request holds the private key, and that is enough to go along.
    let (mut vault, mut thief) = Vault::open(stolen, World::Test).unwrap();
    renew::finish(&mut thief, &mut vault, &answer, &mut Quiet).unwrap();
    let hello = pair.try_write(0, Kind::Hello, b"").unwrap();
    pair.open(1, &hello).unwrap();
    let letter = pair.write(1, b"after the renewal");
    assert_eq!(
        letter::open(&mut thief, &letter).unwrap().text,
        b"after the renewal"
    );
}

// The save

#[test]
fn an_unknown_save_is_refused_and_not_guessed_at() {
    let pair = Pair::new("other save");
    let good = *pair.friends[0].to_bytes().open();
    let read = |at: usize, value: u8| {
        let mut record: [u8; RECORD] = good;
        record[at] = value;
        Friend::from_bytes(World::Test, &record).map(|_| ())
    };
    assert_eq!(read(0, 1), Ok(()));
    // Version, recipe, the spare byte, and the two flags that mean nothing yet.
    for (at, value) in [(0, 0), (0, 2), (22, 0), (22, 2), (23, 1)] {
        assert_eq!(read(at, value), Err(Refusal::Version), "byte {at}");
    }
    for flag in [32, 64] {
        assert_eq!(read(1, good[1] | flag), Err(Refusal::Version));
    }
}

/// A new friend in a place where another one was. The old one never comes back.
#[test]
fn a_new_friend_replaces_the_old_one_for_good() {
    let mut old = Pair::new("old friend");
    for n in 0..9 {
        old.write(0, &[n]);
    }
    let [new, _] = met("new friend", &mut Quiet).unwrap();
    let steps = (0..4 * SLOT)
        .step_by(37)
        .chain([2 * SLOT, 3 * SLOT, 4 * SLOT]);
    for left in steps {
        let mut store = Failing {
            bytes: old.vaults[0].store.clone(),
            left,
        };
        let made = Vault::erase_and_create(&mut store, &new).is_ok();
        assert_eq!(made, left >= 4 * SLOT);
        match Vault::open(store.bytes, World::Test) {
            Ok((_, friend)) if friend.id == new.id => assert!(left >= 3 * SLOT),
            Ok((_, friend)) => assert!(left < 2 * SLOT && friend.id == old.friends[0].id),
            Err(why) => assert!(!made && why == Refusal::SaveLost),
        }
    }
}

/// A save that takes everything but zeros, like a place that cannot be erased.
struct Stubborn(Vec<u8>);

impl Store for Stubborn {
    fn read(&self, at: usize, out: &mut [u8]) {
        self.0.read(at, out);
    }
    fn write(&mut self, at: usize, bytes: &[u8]) {
        if bytes.iter().any(|byte| *byte != 0) {
            self.0.write(at, bytes);
        }
    }
}

#[test]
fn a_place_that_was_not_erased_gets_no_new_friend() {
    let old = Pair::new("old friend");
    let [new, _] = met("new friend", &mut Quiet).unwrap();
    let mut store = Stubborn(old.vaults[0].store.clone());
    let made = Vault::erase_and_create(&mut store, &new).map(|_| ());
    assert_eq!(made, Err(Refusal::Save));
    assert_eq!(store.0, old.vaults[0].store);
}

/// A write that fails is tried again in the same place, and the good copy stays.
#[test]
fn failing_writes_never_reach_the_good_copy() {
    let mut pair = Pair::new("failing");
    pair.write(0, b"");
    let whole = Failing {
        bytes: pair.vaults[0].store.clone(),
        left: usize::MAX,
    };
    let (mut vault, friend) = Vault::open(whole, World::Test).unwrap();
    for left in [50, 100, 200] {
        vault.store.left = left;
        assert_eq!(vault.keep(&friend), Err(Refusal::Save));
        let (_, found) = Vault::open(vault.store.bytes.clone(), World::Test).unwrap();
        assert_eq!(found.id, friend.id);
    }
    vault.store.left = usize::MAX;
    vault.keep(&friend).unwrap();
}

#[test]
#[should_panic(expected = "needs its number in the save")]
fn a_real_friend_has_no_recorded_letters() {
    let mut real = real_player(3, 4000);
    let ask = meet::ask(&mut real, [0; 12]).unwrap();
    let (_, mut friend) = meet::give(&mut real, Path::Cable, &ask, [0; 12]).unwrap();
    Writing::recorded(&mut friend, Kind::Text, b"");
}

// Numbers

#[test]
fn a_friend_who_went_back_is_told_from_a_repeat() {
    for (back, want) in [
        (1, Refusal::WentBack),
        (10, Refusal::WentBack),
        (32, Refusal::WentBack),
        (33, Refusal::TooOld),
        (40, Refusal::TooOld),
    ] {
        let mut pair = Pair::new("went back");
        let save = pair.vaults[0].store.clone();
        for n in 0..back {
            let letter = pair.write(0, &[n]);
            pair.open(1, &letter).unwrap();
        }
        // Our own restart does not forget which letters came.
        pair.vaults[1].keep_both(&pair.friends[1]).unwrap();
        pair.restart(1, pair.vaults[1].store.clone());
        pair.restart(0, save);
        pair.pools[0] = Pool::for_tests("another day");
        let new = pair.write(0, b"something new");
        assert_eq!(pair.open(1, &new), Err(want), "{back}");
        // Both refusals say what helps: write to them. Then the next letter arrives.
        assert!(want.to_string().contains("save went back. Write to them"));
        let back = pair.write(1, b"please send it again");
        // By one letter, the refused one has made up for it already.
        let moved = pair.open(0, &back).unwrap().we_went_back;
        assert_eq!(moved, pair.friends[1].line.high > 1);
        let again = pair.write(0, b"something new");
        assert_eq!(pair.open(1, &again).unwrap().text, b"something new");
    }
}

#[test]
fn a_restart_keeps_the_list_of_opened_letters() {
    let mut pair = Pair::new("list");
    let letters: Vec<_> = (0..20).map(|n| pair.write(0, &[n])).collect();
    for letter in letters.iter().step_by(2) {
        pair.open(1, letter).unwrap();
    }
    pair.vaults[1].keep(&pair.friends[1]).unwrap();
    pair.restart(1, pair.vaults[1].store.clone());
    for (n, letter) in letters.iter().enumerate() {
        let found = pair.open(1, letter).map(|opened| opened.text);
        let want = if n % 2 == 0 {
            Err(Refusal::Repeat)
        } else {
            Ok(vec![n as u8])
        };
        assert_eq!(found, want, "{n}");
    }
}

#[test]
fn a_letter_out_of_order_is_known_when_it_comes_again() {
    let mut pair = Pair::new("late and again");
    let [first, second] = [pair.write(0, b"1"), pair.write(0, b"2")];
    for letter in [&second, &first] {
        pair.open(1, letter).unwrap();
    }
    for letter in [&second, &first] {
        assert_eq!(pair.open(1, letter), Err(Refusal::Repeat));
    }
}

/// A letter that we opened before can still show that our own numbers went back.
#[test]
fn a_repeated_letter_moves_the_numbers_on() {
    let mut pair = Pair::new("repeat heals");
    for _ in 0..5 {
        let letter = pair.write(0, b"");
        pair.open(1, &letter).unwrap();
    }
    let back = pair.write(1, b"I have five");
    pair.open(0, &back).unwrap();
    pair.friends[0].line.next = 2;
    assert_eq!(pair.open(0, &back), Err(Refusal::Repeat));
    assert_eq!(pair.friends[0].line.next, 6);
}

/// Same text, same secret, same chance: the salt still differs when the header does.
#[test]
fn the_salt_depends_on_the_header() {
    let salt_input = |number: u32, side: usize| {
        let mut pair = Pair::new("salt");
        pair.friends[side].line.next = number;
        let mut notes = Written::default();
        forced(&mut pair, side, Kind::Text, b"same", &mut notes);
        let found = notes.0.into_iter().find(|note| note.0 == "salt input");
        found.unwrap().1
    };
    assert_eq!(salt_input(1, 0), salt_input(1, 0));
    assert_ne!(salt_input(1, 0), salt_input(2, 0));
    assert_ne!(salt_input(1, 0), salt_input(1, 1));
}

// Chance

/// Gives the gap before a press, in ticks and in frames.
type Source<'a> = &'a mut dyn FnMut(u32) -> (u32, u16);

/// How many presses of a source count.
fn counted(presses: u32, source: Source) -> (u32, Pool) {
    let mut pool = Pool::player();
    let (mut fine, mut frame, mut count) = (0u32, 0u16, 0);
    for n in 0..presses {
        let (ticks, frames) = source(n);
        fine = fine.wrapping_add(ticks);
        frame = frame.wrapping_add(frames);
        count += u32::from(pool.press(Press {
            key: 1,
            fine: fine as u16,
            frame,
        }));
    }
    (count, pool)
}

/// Ticks of a 1.79 MHz processor in one frame.
const FRAME: u32 = 29_780;

#[test]
fn short_patterns_count_for_nothing() {
    let mut dice = Dice(1);
    let period = EARLIER as u32;
    let sources: &mut [(&str, Source)] = &mut [
        ("two gaps in turn", &mut |n| (1000 + n % 2, 4)),
        ("two gaps far apart", &mut |n| (1000 + n % 2 * 9000, 4)),
        ("autofire of 3 and 4 frames", &mut |n| {
            ((3 + n % 2) * FRAME, 3 + (n % 2) as u16)
        }),
        ("a drift of one tick", &mut |n| {
            (4 * FRAME + u32::from(n % 3 == 0), 4)
        }),
        ("five gaps", &mut |n| ((3 + n * n * 7 % 5) * 256, 3)),
        ("the longest pattern", &mut |n| {
            let place = n % period;
            (4000 + place * place * 211, 4)
        }),
        ("a small jitter", &mut |_| {
            (4 * FRAME + dice.below(u64::from(NEAR)) as u32, 4)
        }),
        ("two gaps that both grow", &mut |n| {
            (1000 + n * 50 + n % 2 * 3000, 4)
        }),
    ];
    for (name, source) in sources {
        let (count, pool) = counted(3000, source);
        assert!(count <= 2 * period, "{name}: {count}");
        assert!(pool.ready_for_letters().is_err(), "{name}");
    }
}

/// Someone who plays, but with a timer that is read once a frame: only the number of frames
/// is new, and there are few of those.
#[test]
fn a_timer_read_once_a_frame_gives_little() {
    let mut dice = Dice(1);
    let (count, _) = counted(3000, &mut |_| {
        let frames = 4 + dice.below(8) as u32;
        (frames * FRAME, frames as u16)
    });
    assert!(count < 300, "{count}");
    let (count, _) = counted(3000, &mut |_| {
        let ticks = 4 * FRAME + dice.below(8 * u64::from(FRAME)) as u32;
        (ticks, (ticks / FRAME) as u16)
    });
    assert!(count > 2800, "{count}");
}

/// What docs/sealed-messages.md admits: these have little or no chance in them, and still
/// count as enough for a key.
#[test]
fn what_the_press_count_does_not_notice() {
    let mut dice = Dice(1);
    let (coarse, _) = counted(3000, &mut |_| {
        let frames = 4 + dice.below(37) as u32;
        (frames * FRAME, frames as u16)
    });
    println!("timer read once a frame: {coarse} of 3000");
    assert!((1000..2000).contains(&coarse));
    let gaps: Vec<u32> = (0..40).map(|_| dice.below(60_000) as u32).collect();
    let patterns: [(&str, Source); 2] = [
        ("a pattern of 40", &mut |n| (gaps[n as usize % 40], 4)),
        ("gaps of 8 times n squared", &mut |n| (8 * n * n, 4)),
    ];
    for (name, source) in patterns {
        let (count, _) = counted(420, source);
        println!("{name}: {count} of 420");
        assert!(count >= FOR_KEYS, "{name}");
    }
}

/// The repetition count test stops at its cutoff, and not one sample before.
#[test]
fn the_same_sample_many_times_in_a_row_stops_everything() {
    let gaps = |equal: u32| {
        // Other gaps with the same low byte, so that only this test can notice.
        let (_, pool) = counted(equal + 1, &mut |n| (77 + n * n * 256, APART));
        pool.ready_for_letters()
    };
    assert!(matches!(
        gaps(SAME_IN_A_ROW - 1),
        Err(Refusal::NeedPresses(_))
    ));
    assert_eq!(gaps(SAME_IN_A_ROW), Err(Refusal::Stuck));
}

#[test]
fn every_mixed_in_byte_counts_towards_the_key() {
    let key = |at: Option<usize>| {
        let mut extra = [7; 600];
        if let Some(at) = at {
            extra[at] = 8;
        }
        let mut pool = Pool::player();
        pool.mix(&extra);
        super::known_bad::play_keys(&mut pool, 1, 2000);
        pool.key::<32>(b"").unwrap()
    };
    let same = key(None);
    for at in [0, 254, 255, 256, 509, 510, 599] {
        assert_ne!(key(Some(at)), same, "{at}");
    }
}

// Parcels

fn one_piece(kind: Parcel, body: &[u8], request: u8) -> Packet {
    let sum = crc32(&[body]);
    Packet {
        kind,
        parcel: sum as u16,
        piece: 0,
        pieces: 1,
        request,
        data: [body, &sum.to_le_bytes()].concat(),
    }
}

#[test]
fn the_same_bytes_as_another_kind_are_another_parcel() {
    let mut answerer = Answerer::new(2048);
    for (request, kind) in [(1, Parcel::Play), (2, Parcel::Letter), (3, Parcel::Play)] {
        answerer
            .hear(one_piece(kind, b"same bytes", request))
            .unwrap();
    }
    let kinds: Vec<_> = answerer.side.got.iter().map(|got| got.0).collect();
    assert_eq!(kinds, [Parcel::Play, Parcel::Letter]);
}

/// Ask one thing and then another, both with the same number. Is each answer about its own request?
fn told_apart(first: u32, second: u32) -> bool {
    let mut answerer = Answerer::new(2048);
    [first, second].into_iter().all(|body| {
        let request = one_piece(Parcel::Play, &body.to_le_bytes(), 7);
        answerer.hear(request.clone()).unwrap().parcel == request.parcel
    })
}

/// Numbers come back after 256 requests, and after a reset. Only the same bytes are a repeat.
#[test]
fn another_request_with_the_same_number_gets_its_own_answer() {
    let mixed_up = (1..=2000).filter(|n| !told_apart(0, *n)).count();
    assert_eq!(mixed_up, 0, "of 2000");
}

/// Two requests that even the checksum of a packet cannot tell apart.
#[test]
fn another_request_with_the_same_checksum_gets_its_own_answer() {
    let sum = |body: u32| {
        let packet = one_piece(Parcel::Play, &body.to_le_bytes(), 7).to_bytes();
        packet[packet.len() - 2..].to_vec()
    };
    let first = sum(0);
    let second = (1..1 << 20).find(|body| sum(*body) == first).unwrap();
    assert!(told_apart(0, second), "{second}");
}

#[test]
fn the_last_finished_parcels_are_remembered() {
    let mut answerer = Answerer::new(2048);
    let mut request = 0;
    let mut arrives = |body: usize| {
        request += 1;
        answerer.hear(one_piece(Parcel::Play, &[body as u8], request));
        !std::mem::take(&mut answerer.side.got).is_empty()
    };
    assert!((0..REMEMBER).all(&mut arrives));
    assert!(!(0..REMEMBER).any(&mut arrives));
    // One more, and the oldest is forgotten.
    assert!(arrives(REMEMBER) && arrives(0) && !arrives(REMEMBER));
}

/// The list of arrived parcels has an end, and nothing is lost when it is full.
#[test]
fn a_full_list_makes_the_other_side_wait() {
    let gb = by_name("gb").unwrap();
    for from in 0..2 {
        let mut link = Link::new(1, Faults::NONE, gb, gb);
        for n in 0..HOLD {
            assert!(link.load(from, Parcel::Letter, &[n as u8; 200]));
            assert_eq!(link.run(from, &mut Quiet), Some(State::Done));
        }
        assert!(link.load(from, Parcel::Letter, &[99; 200]));
        for _ in 0..20_000 {
            link.step(&mut Quiet);
        }
        assert_eq!(link.side(1 - from).got.len(), HOLD);
        assert_eq!(link.side(from).out.as_ref().unwrap().state, State::Sending);
        assert_eq!(link.side(1 - from).got.remove(0).1, [0; 200]);
        assert_eq!(link.run(from, &mut Quiet), Some(State::Done));
        assert_eq!(link.side(1 - from).got.last().unwrap().1, [99; 200]);
    }
    let mut answerer = Answerer::new(64);
    for n in 0..1000u32 {
        answerer.hear(one_piece(Parcel::Play, &n.to_le_bytes(), n as u8));
    }
    assert_eq!(answerer.side.got.len(), HOLD);
}

/// The first piece already shows that the whole cannot fit.
#[test]
fn a_parcel_that_cannot_fit_is_refused_at_once() {
    let first = |pieces| {
        Answerer::new(512).hear(Packet {
            kind: Parcel::Letter,
            parcel: 1,
            piece: 0,
            pieces,
            request: 1,
            data: vec![0; 32],
        })
    };
    assert_eq!(first(17).unwrap().kind, Parcel::Have);
    let refused = first(18).unwrap();
    assert_eq!((refused.kind, refused.data), (Parcel::No, vec![TOO_LONG]));
}

/// A request to fetch is not answered by `Have`, and a piece is not answered by `Nothing`.
#[test]
fn an_answer_of_the_wrong_kind_changes_nothing() {
    let answer = |request: &Packet, kind, data: Vec<u8>| Packet {
        kind,
        piece: 0,
        pieces: 1,
        data,
        ..request.clone()
    };
    let mut asker = Asker::new(2048, 100);
    let fetch = asker.step(0).unwrap();
    assert_eq!(fetch.kind, Parcel::Want);
    for wrong in [Parcel::Have, Parcel::No] {
        asker.hear(answer(&fetch, wrong, vec![0; 5]));
        assert_eq!(asker.step(1), None, "{wrong:?} ended the request");
    }
    asker.hear(answer(&fetch, Parcel::Nothing, Vec::new()));
    asker.side.out = Outgoing::new(Parcel::Play, b"move", 32);
    let piece = asker.step(2).unwrap();
    assert_eq!(piece.kind, Parcel::Play);
    for wrong in [Parcel::Nothing, Parcel::Letter] {
        asker.hear(answer(&piece, wrong, piece.data.clone()));
        assert_eq!(asker.step(3), None, "{wrong:?} ended the request");
        assert!(asker.side.got.is_empty());
    }
}

#[test]
fn a_save_of_its_own_opens_again() {
    let pair = Pair::new("own");
    let made = vault(&pair.friends[0]).unwrap();
    let (_, found) = Vault::open(made.store, World::Test).unwrap();
    assert_eq!(found.to_bytes(), pair.friends[0].to_bytes());
}
