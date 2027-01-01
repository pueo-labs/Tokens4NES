//! `cargo t4 pack`. Not built yet, see issue #184.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "pack",
    about: "Make the release folder for a real cartridge",
    run: None,
};
