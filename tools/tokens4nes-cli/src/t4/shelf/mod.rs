//! The shelf: small files that every Tokens4 kit holds a copy of.
//!
//! The originals live in Tokens4NES. Each kit lists its copies in
//! `shared/sources.tsv`, and a test fails when a copy and its row disagree.
//! Files here use the standard library and each other, and know nothing about
//! any machine. Machine rules belong in the kit, next to the verb they serve.

// Every kit takes the whole shelf and uses the parts it needs.
#![allow(dead_code)]

pub mod hash;
pub mod host;
pub mod json;
pub mod lines;
pub mod paths;
pub mod png;
pub mod report;
pub mod route;
pub mod sources;
pub mod wav;
