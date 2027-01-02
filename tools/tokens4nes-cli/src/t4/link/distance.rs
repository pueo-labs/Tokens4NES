//! Making a friend at a distance, with X-Wing alone. Optional, and very slow on some machines.
//!
//! 1. One side sends INVITE: an X-Wing public key that anyone can read.
//! 2. The other runs HPKE's SetupBaseS and sends WELCOME. Both now hold a secret.
//! 3. The friends compare [`Friend::code`] in person or by voice. Until both have said that the
//!    codes are equal, only empty letters can be written or opened.
//!
//! Nothing in the exchange itself says who is at the other end. Step 3 is the part that does.
//!
//! INVITE: version, kind 7, flags, recipe, friendship (8), name (12), public key (1216).
//! WELCOME: version, kind 8, flags, recipe, friendship (8), name (12), the X-Wing ciphertext
//! (1120) and HPKE's tag over an empty text (16).

use super::bytes::{Notes, Refusal, Secret, take};
use super::chacha::TAG;
use super::friend::{Friend, ID, Line, NAME};
use super::hpke::{self, NOTHING};
use super::meet::{check, mark, start};
use super::random::Pool;
use super::renew::for_key;
use super::xwing;

const HEAD: usize = 24;
pub const INVITE: usize = HEAD + xwing::PUBLIC;
pub const WELCOME: usize = HEAD + xwing::CIPHERTEXT + TAG;

/// What the inviting side holds until the answer comes. It is not saved: after a power cut
/// the friends begin again.
pub struct Waiting {
    private: Secret<32>,
    head: [u8; HEAD],
    test: bool,
}

fn head(kind: u8, test: bool, id: &[u8], name: &[u8; NAME]) -> [u8; HEAD] {
    let mut out = [0; HEAD];
    out[..4].copy_from_slice(&start(kind, test));
    out[4..12].copy_from_slice(id);
    out[12..].copy_from_slice(name);
    out
}

pub fn invite(
    pool: &mut Pool,
    name: [u8; NAME],
    notes: &mut impl Notes,
) -> Result<(Vec<u8>, Waiting), Refusal> {
    let private: Secret<32> = pool.key(&name)?;
    notes.note("X-Wing private key", || private.open().to_vec());
    let id: [u8; ID] = mark(pool.salt(&name)?, pool.is_test());
    let test = pool.is_test();
    let head = head(7, test, &id, &name);
    let mut out = head.to_vec();
    out.extend(xwing::public_key(private.open(), notes));
    Ok((
        out,
        Waiting {
            private,
            head,
            test,
        },
    ))
}

/// The two headers, so that a change to either name or to the friendship changes the secret.
fn info(invite: &[u8], welcome: &[u8]) -> Vec<u8> {
    [&invite[..HEAD], &welcome[..HEAD]].concat()
}

/// `known` are the numbers of all friendships on this machine. Whoever writes an INVITE picks
/// its number, and could pick one that is in use here.
pub fn welcome(
    pool: &mut Pool,
    known: &[[u8; ID]],
    invite: &[u8],
    name: [u8; NAME],
    notes: &mut impl Notes,
) -> Result<(Vec<u8>, Friend), Refusal> {
    let test = pool.is_test();
    check(invite, INVITE, 7, test)?;
    let id: [u8; ID] = take(invite, 4);
    if mark(id, test) != id {
        return Err(Refusal::TestKey);
    }
    if known.contains(&id) {
        return Err(Refusal::Taken);
    }
    let public = &invite[HEAD..];
    let chance: Secret<{ xwing::CHANCE }> = pool.key(&for_key(&id, public))?;
    notes.note("chance for X-Wing", || chance.open().to_vec());
    let mut out = head(8, test, &id, &name).to_vec();
    let info = info(invite, &out);
    let (sent, mut context) = hpke::send(public, chance.open(), &info, NOTHING, notes)?;
    let tag = context.seal(&out, &[])?;
    out.extend(sent);
    out.extend(tag);
    let line = Line::new(1, context.epoch_secret(notes));
    Ok((out, Friend::new(id, take(invite, 12), true, test, line)))
}

pub fn finish(
    waiting: &Waiting,
    welcome: &[u8],
    notes: &mut impl Notes,
) -> Result<Friend, Refusal> {
    check(welcome, WELCOME, 8, waiting.test)?;
    if welcome[4..12] != waiting.head[4..12] {
        return Err(Refusal::Stranger);
    }
    let (head, rest) = welcome.split_at(HEAD);
    let (sent, tag) = rest.split_at(xwing::CIPHERTEXT);
    let info = info(&waiting.head, head);
    let mut context = hpke::receive(waiting.private.open(), sent, &info, NOTHING, notes)?;
    context.open(head, tag)?;
    let line = Line::new(1, context.epoch_secret(notes));
    let id = take(welcome, 4);
    Ok(Friend::new(
        id,
        take(welcome, 12),
        false,
        waiting.test,
        line,
    ))
}
