//! The agent kit on the host: one small loop that looks, chooses, checks, asks, acts and notes.
//!
//! The design is docs/agent-kit.md. Everything here uses the standard library only and is meant
//! to be copied unchanged to the other Tokens4 repositories, except `machine.rs`.

// This is a library inside a program. Apps and the later `cargo t4` verbs use the rest.
#![cfg_attr(not(test), allow(dead_code))]

pub mod board;
pub mod command;
pub mod compile;
pub mod examples;
pub mod layout;
pub mod machine;
pub mod machines;
pub mod policy;
pub mod replay;
pub mod runs;
pub mod save;
pub mod score;
pub mod sim;
pub mod source;
pub mod trace;
pub mod view;

#[cfg(test)]
mod known_bad;
#[cfg(test)]
mod must_pass;
