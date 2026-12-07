# Seeded randomness lives in the GameState

Amended by ADR-0059: the engine crate now also holds the Uniform Random Policy, a caller-side generator; game execution still draws only from the GameState's Random State (marked where it stands).

The Random State is the engine's only source of randomness *(Amended by ADR-0059: of game execution; see below)*. It is xoshiro256** seeded by SplitMix64, with Lemire's unbiased bounded draws and a Fisher–Yates shuffle, implemented in this repository with integer arithmetic only so it behaves identically on every platform, build profile and compiler version, including `wasm32-unknown-unknown`. It is a plain value stored in the GameState and advanced explicitly; there is no global or hidden generator. No other source of randomness is allowed in the engine *(Amended by ADR-0059: in game execution; the engine crate also contains the Uniform Random Policy, `tcg_engine::policy`, whose own `RandomState` is derived from the Seed and read by no transition, so the rule holds for every Game's Validation, Execution and Events)*: no OS entropy, RNG crates, wall-clock time or hash seeds. Known-answer tests pin its output. Any change to that output must be deliberate and versioned, through a superseding ADR and new vectors, because Game records will depend on it.

**Status**: accepted
