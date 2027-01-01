//! `cargo t4 watch`. Not built yet. It waits until the other verbs have made
//! a finished game.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "watch",
    about: "Edit a file and see it in the running game",
    run: None,
};
