//! `cargo t4 new`. Not built yet, see issue #184.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "new",
    about: "Start a small finished game to change",
    run: None,
};
