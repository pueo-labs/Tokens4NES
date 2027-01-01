//! `cargo t4 build`. Not built yet, see issue #184.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "build",
    about: "Build the game in this folder into one image",
    run: None,
};
