//! `cargo t4 test`. Not built yet, see issue #181.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "test",
    about: "Play every route and compare what happened",
    run: None,
};
