//! `cargo t4 save`. Not built yet, see issue #184.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "save",
    about: "Test damaged, old and half-written saves",
    run: None,
};
