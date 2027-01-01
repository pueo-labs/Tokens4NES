//! `cargo t4 run`. Not built yet, see issue #181.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "run",
    about: "Play a route and keep its pictures, sound and state",
    run: None,
};
