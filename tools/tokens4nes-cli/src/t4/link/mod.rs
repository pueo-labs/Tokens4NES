//! Messages between machines on the host: packets for plain play, and sealed letters.
//!
//! EXPERIMENTAL AND UNREVIEWED. NOT FOR REAL SECRETS. Read docs/sealed-messages.md first.
//!
//! Everything here uses the standard library only, names no adapter and is meant to be copied
//! unchanged to the other Tokens4 repositories. Native code must match it byte for byte.

// This is a library inside a program. Native checks and later commands use the rest.
#![cfg_attr(not(test), allow(dead_code))]

pub mod bytes;
pub mod carry;
pub mod chacha;
pub mod command;
pub mod distance;
pub mod friend;
pub mod hpke;
pub mod keccak;
pub mod letter;
pub mod meet;
pub mod mlkem;
pub mod packet;
pub mod random;
pub mod renew;
pub mod runs;
pub mod vectors;
pub mod wire;
pub mod x25519;
pub mod xwing;

#[cfg(test)]
mod known_bad;
#[cfg(test)]
mod limits;
#[cfg(test)]
mod must_pass;
#[cfg(test)]
mod search;
