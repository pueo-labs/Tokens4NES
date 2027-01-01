//! `cargo t4 map`. Not built yet, see issue #183.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "map",
    about: "Build levels, collision and objects",
    run: None,
};
