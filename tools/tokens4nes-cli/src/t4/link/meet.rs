//! Making a friend, in person, with a cable between the two machines.
//!
//! 1. The taker sends ASK: 16 bytes of its own chance, and a name.
//! 2. The giver makes the public name and the secret, and sends GIVE.
//! 3. Each side writes a sealed hello. When it opens, both know that they hold the same secret.
//!
//! GIVE is not hidden. Whoever can read the cable at that moment can read every letter until
//! the next renewal. That is why it is refused on anything but a cable.

use super::bytes::{Refusal, Secret, take};
use super::friend::{Friend, ID, Line, NAME, RECIPE, TEST_ID};
use super::hpke::SECRET;
use super::random::Pool;

pub const ASK: usize = 32;
pub const GIVE: usize = 88;

/// What lies between the two machines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    /// A cable that both friends can see from end to end.
    Cable,
    /// Anything that someone else runs or can listen to: an adapter, a relay, a network, radio.
    Relayed,
}

pub(super) fn start(kind: u8, test: bool) -> [u8; 4] {
    [1, kind, u8::from(test) << 7, RECIPE]
}

pub fn ask(pool: &mut Pool, name: [u8; NAME]) -> Result<Vec<u8>, Refusal> {
    let chance: [u8; 16] = pool.salt(&name)?;
    let mut out = start(3, pool.is_test()).to_vec();
    out.extend(chance);
    out.extend(name);
    Ok(out)
}

/// Answer an ASK. The chance of the taker is mixed in, so that a giver whose machine was put
/// back to an earlier moment does not give two friends the same secret.
pub fn give(
    pool: &mut Pool,
    path: Path,
    asked: &[u8],
    name: [u8; NAME],
) -> Result<(Vec<u8>, Friend), Refusal> {
    if path != Path::Cable {
        return Err(Refusal::CableOnly);
    }
    check(asked, ASK, 3, pool.is_test())?;
    let made: Secret<{ ID + SECRET }> = pool.key(asked)?;
    let id = mark(take(made.open(), 0), pool.is_test());
    let secret = Secret::new(take(made.open(), ID));
    let mut out = start(4, pool.is_test()).to_vec();
    out.extend(id);
    out.extend(secret.open());
    out.extend(name);
    Ok((
        out,
        friend(id, take(asked, 20), false, pool.is_test(), secret),
    ))
}

/// Take a GIVE. `pool` only says whether this is a test, and `known` are the numbers of all
/// friendships on this machine.
pub fn accept(
    pool: &Pool,
    path: Path,
    known: &[[u8; ID]],
    given: &[u8],
) -> Result<Friend, Refusal> {
    if path != Path::Cable {
        return Err(Refusal::CableOnly);
    }
    check(given, GIVE, 4, pool.is_test())?;
    let id: [u8; ID] = take(given, 4);
    let secret = Secret::new(take(given, 12));
    if id.starts_with(TEST_ID) != pool.is_test() {
        return Err(Refusal::TestKey);
    }
    if known.contains(&id) {
        return Err(Refusal::Taken);
    }
    if *secret.open() == [0; SECRET] {
        return Err(Refusal::BadKey);
    }
    Ok(friend(id, take(given, 76), true, pool.is_test(), secret))
}

/// Test friendships say so in their public name, and real ones never do.
pub(super) fn mark(mut id: [u8; ID], test: bool) -> [u8; ID] {
    if test {
        id[..4].copy_from_slice(TEST_ID);
    } else if id.starts_with(TEST_ID) {
        id[0] ^= 1;
    }
    id
}

pub(super) fn check(bytes: &[u8], length: usize, kind: u8, test: bool) -> Result<(), Refusal> {
    if bytes.len() != length {
        return Err(Refusal::Shape);
    }
    if bytes[..2] != [1, kind] {
        return Err(Refusal::Version);
    }
    if bytes[3] != RECIPE {
        return Err(Refusal::Version);
    }
    if bytes[2] != u8::from(test) << 7 {
        return Err(Refusal::TestKey);
    }
    Ok(())
}

fn friend(
    id: [u8; ID],
    name: [u8; NAME],
    taker: bool,
    test: bool,
    secret: Secret<SECRET>,
) -> Friend {
    Friend::new(id, name, taker, test, Line::new(0, secret))
}
