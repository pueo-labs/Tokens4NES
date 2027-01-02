//! `cargo t4 sound`. Not built yet, see issue #182.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "sound",
    about: "Build music and effects for the kit's player",
    run: None,
};
