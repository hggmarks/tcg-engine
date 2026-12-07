# The Uniform Random Policy in the engine

Amended by ADR-0060: the session of [59], `tcg-wasm` and the Session Error exist (marked where the clause stands).

Amended by ADR-0061: the binding of [60] exists (marked where the clause stands).

Amends ADR-0020 (where the policy and `POLICY_STREAM` live; "the engine core stays free of AI and harness code"), ADR-0006 (the engine's only source of randomness), ADR-0054 (the loader's wasm32 build, a checked fact there) and ADR-0055 (the wasm32 crates of the gate). Ticket [58] (#141) of the Phase J roadmap #139. No ruleset, catalog, deck, pin, Golden Game, digest or coverage count changes: the policy draws the same Actions.

**Decision.** The Uniform Random Policy is a public type of the engine crate, `tcg_engine::policy::UniformRandomPolicy`, so that self-play and the session of [59] share one rule instead of two copies. `UniformRandomPolicy::for_seed(seed)` owns a `RandomState::from_seed(Seed(seed.0 ^ POLICY_STREAM))`, and `choose(&mut self, legal_actions: &[A]) -> Option<&A>` returns index `next_below(len)` of the Legal Actions the caller lists in Listing Order. An empty listing yields `None` and draws nothing, so the stream does not advance; a listing of one Action still draws. `POLICY_STREAM` moves with it, unchanged (`0x706f_6c69_6379_5f31`). The struct holds its own `RandomState` so that the session of [59] can own it and clone or compare it.

**It is a caller, not execution.** The policy is a caller-side choice of Actions. It is not on the execution path (Validation, Execution, Events), takes no GameState and no `Ruleset`, and chooses over a slice, so it is independent of any ruleset. It never reads or advances the GameState's Random State, because its generator is a separate value.

**Conflict with ADR-0006, flagged.** ADR-0006 says "No other source of randomness is allowed in the engine". The engine crate now contains a second generator. The decision stands in a narrower form: game execution (Game creation, `transition`, `apply`, the Replay) still draws only from the Random State stored in the GameState, and no transition reads the policy's generator. The policy's generator is the same portable, integer-only `RandomState`, so a Seed gives the same Game on every platform. ADR-0006 is amended in place.

**Conflict with ADR-0020, flagged.** ADR-0020 puts the policy in `tcg-selfplay` and keeps the engine core "free of AI and harness code". The policy is now in the engine crate; the harness (`self_play`, the Invariants, `verify_record`) stays in `tcg-selfplay`, which uses the engine's policy and re-exports nothing it no longer owns (`POLICY_STREAM` is no longer a `tcg_selfplay` item). The engine still has no dependency and no I/O (`tests/architecture.rs`). ADR-0020 is amended in place.

**The gate.** `cargo build -p tcg-loader --target wasm32-unknown-unknown` joins the gate in `CLAUDE.md`, `README.md` and CI, because [59] runs the loader inside WASM. It passes on `main` before this ticket (ADR-0054 had checked the same build for `sha2`).

**Out of scope, by design.** Another policy; any change to which Action is drawn; the session of [59], `tcg-wasm` and the Session Error ([59], [60]) *(Amended by ADR-0060: the session, `tcg-wasm` and the Session Error are ticket [59]'s and exist; only the binding is [60]'s *(Amended by ADR-0061: the binding exists, ticket [60]'s `bindings` module of `tcg-wasm`)*)*.

**Status**: accepted
