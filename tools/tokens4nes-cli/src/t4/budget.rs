//! `cargo t4 budget`. Not built yet, see issue #181.

use super::Verb;

pub const VERB: Verb = Verb {
    name: "budget",
    about: "Show the worst frame, the free space and who used them",
    run: None,
};
