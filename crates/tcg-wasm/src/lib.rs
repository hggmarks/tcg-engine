//! The Local Game: a session in which one person plays the Human Seat of a Game against the
//! Uniform Random Policy (ADR-0060), and nothing else.
//!
//! The crate is plain Rust over the engine, the loader and the Wire Format. It names no
//! `wasm-bindgen` and no JavaScript: that binding is a later ticket's. It owns the GameState and
//! never returns it: what leaves the session is an Observed Step document of the Human Seat, the
//! Game Record once the Game has a Terminal Outcome, and a Session Error.
//!
//! "No panics on any input" is a lint (ADR-0053), as in the engine, the loader and the wire crate.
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

pub mod bindings;
pub mod session;
