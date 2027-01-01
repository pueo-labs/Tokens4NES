//! Changing the secret of a friendship, over any path, with X-Wing and the old secret together.
//!
//! 1. One side makes an X-Wing key pair, keeps the private key in its save and sends the public
//!    key in a sealed letter.
//! 2. The other side runs HPKE's SetupPSKS and sends ANSWER. It holds the new secret as a spare
//!    and keeps writing with the old one.
//! 3. The first side runs SetupPSKR, switches, and writes a sealed hello with the new secret.
//! 4. Each side drops the old secret when a letter with the new one has opened.
//!
//! ANSWER: version, kind 2, flags, recipe, friendship (8), new epoch (2), the X-Wing ciphertext
//! (1120) and HPKE's tag over an empty text (16).

use super::bytes::{Notes, Refusal, Secret};
use super::chacha::TAG;
use super::friend::{Friend, Line, RECIPE, Store, Vault};
use super::hpke::{self, Known, SECRET, export};
use super::random::Pool;
use super::xwing;

const HEAD: usize = 14;
pub const ANSWER: usize = HEAD + xwing::CIPHERTEXT + TAG;
const PSK_LABEL: &[u8] = b"t4-renew";

fn head(friend: &Friend, taker: bool, epoch: u16) -> [u8; HEAD] {
    let mut out = [0; HEAD];
    out[..4].copy_from_slice(&[1, 2, u8::from(taker) | u8::from(friend.test) << 7, RECIPE]);
    out[4..12].copy_from_slice(&friend.id);
    out[12..].copy_from_slice(&epoch.to_le_bytes());
    out
}

/// What both already share, taken from the old secret under its own label.
fn known(line: &Line, notes: &mut impl Notes) -> Secret<SECRET> {
    let psk = Secret::with(|out| export(line.suite(), &line.secret, &[PSK_LABEL], out));
    notes.note("pre-shared key for HPKE", || psk.open().to_vec());
    psk
}

fn next_epoch(friend: &Friend) -> Result<u16, Refusal> {
    friend.line.epoch.checked_add(1).ok_or(Refusal::UsedUp)
}

/// Step 1. Send the public key that comes back as a letter of kind `Renew`.
pub fn ask(
    friend: &mut Friend,
    vault: &mut Vault<impl Store>,
    pool: &mut Pool,
    notes: &mut impl Notes,
) -> Result<Vec<u8>, Refusal> {
    if pool.is_test() != friend.test {
        return Err(Refusal::TestKey);
    }
    if !friend.checked {
        return Err(Refusal::CompareFirst);
    }
    if !friend.proven || friend.spare.is_some() {
        return Err(Refusal::NotNow);
    }
    next_epoch(friend)?;
    let private: Secret<32> = pool.key(&friend.id)?;
    notes.note("X-Wing private key", || private.open().to_vec());
    let public = xwing::public_key(private.open(), notes);
    friend.asked = Some(private);
    vault.keep(friend)?;
    Ok(public)
}

/// Step 2. When both asked at once, the one who gave the secret at the meeting goes first.
pub fn answer(
    friend: &mut Friend,
    vault: &mut Vault<impl Store>,
    pool: &mut Pool,
    public: &[u8],
    notes: &mut impl Notes,
) -> Result<Vec<u8>, Refusal> {
    if pool.is_test() != friend.test {
        return Err(Refusal::TestKey);
    }
    let unfinished = (friend.spare.as_ref()).is_some_and(|old| old.epoch < friend.line.epoch);
    if unfinished || (friend.asked.is_some() && !friend.taker) {
        return Err(Refusal::NotNow);
    }
    let epoch = next_epoch(friend)?;
    let chance: Secret<{ xwing::CHANCE }> = pool.key(&friend.id)?;
    notes.note("chance for X-Wing", || chance.open().to_vec());
    let mut out = head(friend, friend.taker, epoch).to_vec();
    let psk = known(&friend.line, notes);
    let id = Known {
        psk: psk.open(),
        id: &friend.id,
    };
    let (sent, mut context) = hpke::send(public, chance.open(), &out, id, notes)?;
    let tag = context.seal(&out, &[])?;
    friend.spare = Some(Line::new(epoch, context.exporter.copy()));
    friend.asked = None;
    vault.keep(friend)?;
    out.extend(sent);
    out.extend(tag);
    notes.note("ANSWER", || out.clone());
    Ok(out)
}

/// Step 3. Write a `Hello` after this.
pub fn finish(
    friend: &mut Friend,
    vault: &mut Vault<impl Store>,
    answer: &[u8],
    notes: &mut impl Notes,
) -> Result<(), Refusal> {
    if answer.len() != ANSWER {
        return Err(Refusal::Shape);
    }
    let private = friend.asked.as_ref().ok_or(Refusal::NotNow)?;
    let epoch = next_epoch(friend)?;
    let (start, rest) = answer.split_at(HEAD);
    if start[..2] != [1, 2] || start[3] != RECIPE {
        return Err(Refusal::Version);
    }
    if start != head(friend, !friend.taker, epoch) {
        return Err(if start[4..12] == friend.id {
            Refusal::NotNow
        } else {
            Refusal::Stranger
        });
    }
    let (sent, tag) = rest.split_at(xwing::CIPHERTEXT);
    let psk = known(&friend.line, notes);
    let id = Known {
        psk: psk.open(),
        id: &friend.id,
    };
    let mut context = hpke::receive(private.open(), sent, start, id, notes)?;
    context.open(start, tag)?;
    let new = Line::new(epoch, context.exporter.copy());
    friend.spare = Some(std::mem::replace(&mut friend.line, new));
    friend.asked = None;
    vault.keep_both(friend)
}

/// Step 4, called for every letter that opened. True when the old secret was dropped.
pub(super) fn heard_from(friend: &mut Friend, on_spare: bool) -> bool {
    let Some(spare) = &friend.spare else {
        return false;
    };
    let spare_is_new = spare.epoch > friend.line.epoch;
    if on_spare && spare_is_new {
        // The friend has switched, so we can.
        friend.line = friend.spare.take().expect("checked above");
        true
    } else if !on_spare && !spare_is_new {
        // The friend writes with the new secret now.
        friend.spare = None;
        true
    } else {
        false
    }
}
