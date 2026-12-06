//! The Wire Format of the engine's values: a Game Record and an Action as canonical JSON
//! (ADR-0055).
//!
//! "No panics on any input" is a lint (ADR-0053), as in the engine and the loader.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::dbg_macro
)]
