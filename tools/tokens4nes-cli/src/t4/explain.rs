//! `cargo t4 explain`. Not built yet, see issue #181.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "explain",
    about: "Explain a rule in plain words, with fixes",
    run: None,
};
