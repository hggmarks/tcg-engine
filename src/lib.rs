//! The generic, deterministic Trading Card Game engine core.
//!
//! The engine executes Actions against an explicit GameState and produces
//! Events. Game rules belong to Rulesets, not to this crate.
//!
//! Determinism is a fundamental requirement. The rules that protect it
//! (no `HashMap`/`HashSet`, floating point, wall-clock time, threads,
//! environment access or I/O; seeded randomness only; no panics) are listed
//! in the "Determinism rules" section of `CLAUDE.md`, and most are enforced
//! by `clippy.toml` and `[workspace.lints]`.
//!
//! "No panics on any input" is a lint (ADR-0053): the attribute below denies it for the whole
//! crate, and the root `clippy.toml` allows `unwrap`, `expect`, `panic` and indexing in tests only.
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

pub mod policy;
pub mod random;

pub mod card_catalog;
pub mod content_hash;
pub mod deck_list;
pub mod declarative;
pub mod definition_path;
mod id;
pub mod player;
pub mod ruleset;
pub mod ruleset_definition;
pub mod runtime;
pub mod toy;
pub mod turn;

#[cfg(test)]
mod panic_lint_tests {
    /// The panic lints denied at the crate root (ADR-0053) do not reach `#[cfg(test)]` code: the
    /// root `clippy.toml` allows `unwrap`, `expect`, `panic` and indexing in tests.
    #[test]
    fn a_test_only_unwrap_still_compiles() {
        let parsed = "7".parse::<u8>().unwrap();
        assert_eq!(parsed, 7);
    }
}
