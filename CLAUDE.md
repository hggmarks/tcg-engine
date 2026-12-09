## Agent skills
 
### Project
 
This repository contains a generic, deterministic Trading Card Game (TCG) engine.
 
The long-term goal is to provide a reusable simulation engine that can support:
- Any TCGs through a ruleset
- deterministic simulation
- browser/WASM applications
- desktop and mobile applications
- future graphical clients
- online multiplayer
- AI training and self-play
- replay and debugging
The engine is the source of truth for game execution.
 
### Core Architectural Principles
 
- The game state MUST be explicit and fully contained in the current game state.
- There MUST be no global mutable game state.
- Actions represent player/system intent.
- The engine validates actions before executing them.
- Events represent facts that occurred during execution.
- Effects describe game behavior and are resolved by the engine following the ruleset.
- Rules belong to a Ruleset, not to the generic engine.
- Card definitions are immutable game data.
- Card instances represent runtime state.
- Derived values should be calculated rather than duplicated as mutable state.
- The core engine MUST remain independent of UI, networking, persistence, and AI.
- Deterministic execution is a fundamental requirement.
- Prefer strong types and explicit domain concepts over generic primitives.
- Avoid premature abstractions. Let the domain emerge through incremental development.
### Domain Model
 
The current conceptual model is:
 
Game:
 
→ GameState
→ Players
→ Zones
→ Card Instances
→ Effects / Modifiers
 
Execution follows:
 
Action:
 
→ Validation
→ Execution
→ Events
→ New GameState
 
Card behavior follows:
 
Card:
→ Effects
→ Ruleset / Engine
→ New GameState
 
These are conceptual models, not implementation requirements. Do not assume specific implementation unless stated otherwise.
 
### Development Philosophy
 
Do not attempt to design the entire engine upfront.
 
Prefer:
 
understand → question → decide → document → implement → validate
 
over:
 
design everything → implement everything
 
When a design decision is uncertain, surface the uncertainty and investigate it before implementing.
 
Do not invent requirements merely to make implementation easier.
 
Plan the steps and tasks before development.
 

## Definition of Done and the gate

A ticket is done when all of this holds:

- The gate below passes.
- Every acceptance criterion is covered by a test named in `CONTEXT.md` vocabulary.
- New or changed domain terms are in `CONTEXT.md`.
- Decisions are recorded as short ADRs in `docs/adr/`, and any conflict with an existing ADR is flagged.
- When a new ADR changes a statement of an older ADR, the same PR edits the older ADR's body with an `Amended by ADR-NNNN:` line under the older ADR's title (a new line below the first paragraph fails, `tests/adr_back_links.rs`, ADR-0064) and marks each affected clause where it stands (flagging the conflict alone is not enough); the old text is kept, which `tests/adr_back_links.rs` checks against the merge base (ADR-0058; the lines of `CONTEXT.md` that carry a marker keep their text too, ADR-0067), and an ADR that carries `Amended by ADR-X` is named in ADR-X's `Amends` sentence, which the same file checks (ADR-0062), and an open item an ADR decides is amended too (`docs/adr/open-items.md`, `tests/adr_open_items.rs`, ADR-0058), and a phrase the ADR lists in its `**Amended phrases.**` paragraph is marked `Amended by ADR-NNNN` wherever it is restated, in docs and in doc comments (`tests/adr_restatements.rs`, ADR-0061), and an ADR from ADR-0068 on that has an `Amends` sentence has that paragraph, which may say `none` (`tests/adr_restatements.rs`, ADR-0068), and an older ADR whose out-of-scope clause names a guardrail that a newer ADR implements carries `Amended by` that ADR (`tests/adr_back_links.rs`, ADR-0068).
- Rule decisions are mirrored in `rulesets/leader-ruleset/leader-ruleset.md` and `.yaml`. The Small Ruleset (`rulesets/small-ruleset/`) is frozen since Phase C, the Effects Ruleset (`rulesets/effects-ruleset/`) since Phase F, the Response Ruleset (`rulesets/response-ruleset/`) since Phase G and the Duel Ruleset (`rulesets/duel-ruleset/`) since Phase K: none changes (ADR-0022, ADR-0037, ADR-0041, ADR-0069).
- Nothing under the ticket's *Out of scope* is introduced.

The gate (toolchain pinned in `rust-toolchain.toml`; `--all`/`--workspace` so later members are covered):

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p tcg-wasm --target wasm32-unknown-unknown --all-targets -- -D warnings
cargo test --workspace
cargo build -p tcg-engine --target wasm32-unknown-unknown
cargo build -p tcg-wire --target wasm32-unknown-unknown
cargo build -p tcg-loader --target wasm32-unknown-unknown
cargo build -p tcg-wasm --target wasm32-unknown-unknown
cargo test -p tcg-wasm --target wasm32-unknown-unknown --test node_smoke
```

The last line needs Node and `wasm-bindgen-cli` at the pinned version (`crates/tcg-wasm/README.md`, ADR-0061); `cargo test --workspace` needs neither.

## Determinism rules

| Rule | Enforced by |
|---|---|
| No `HashMap`/`HashSet`; use `Vec`, `BTreeMap`, `BTreeSet` | `clippy.toml` `disallowed-types` |
| No wall-clock time, threads or environment access | `clippy.toml` `disallowed-methods` |
| No floating point arithmetic | `clippy::float_arithmetic` in `[workspace.lints]` |
| No `unsafe` | `unsafe_code = "forbid"` in `[workspace.lints]` |
| Overflow checks on in every profile, release included | `overflow-checks = true` in each `[profile.*]` |
| No I/O in the engine core | `tests/architecture.rs` (`the_engine_source_names_no_std_io`, `the_engine_has_no_dependency`) and the `print_stdout`, `print_stderr` and `dbg_macro` lints denied at the crate roots (ADR-0053, ADR-0055, ADR-0060) |
| No panics on any input: checked arithmetic, typed errors | `#![deny(clippy::unwrap_used, ..)]` at the crate roots of `tcg-engine`, `tcg-loader`, `tcg-wire` and `tcg-wasm` (ADR-0053, ADR-0055, ADR-0060) |
| The only randomness of game execution is the seeded RNG stored in the GameState; the Uniform Random Policy (`tcg_engine::policy`) is a caller with its own seeded stream that no transition reads (ADR-0059) | documented, enforced in review |
| Anything where order matters is a list (ADR-0004) | documented, enforced in review |

- New crates must set `[lints] workspace = true` and must not add their own `clippy.toml` (it would shadow the root one).
- A local `allow`/`expect` needs `reason = "..."` (`clippy::allow_attributes_without_reason`) and is allowed only in `examples/` and `benches/`.

## Working on roadmap tickets

- The current roadmap is the single open issue labelled `roadmap`, one per phase; tickets are its sub-issues, taken in `[nn]` order once unblocked.
- One branch `ticket/<n>-<slug>` and one PR containing `Closes #<n>` per ticket.
- Stop and ask: when an ambiguity the ticket does not cover would change game rules or a public contract, do not invent a rule. Comment the question, the options and a recommendation on the ticket, add the `needs-info` label, and stop.
- A PR is merged only when its `review-verdict` status is green: the last review comment ends with `<!-- review-verdict: READY TO MERGE @ <head sha> -->` for its current head. Nothing is pushed to a merged branch; a late fix goes in a follow-up PR.

## Guardrails: every repeated mistake becomes a check

Prose rules are the weakest layer. `docs/guardrails.md` holds the procedure, the trust pyramid (repository constraint > static analysis > test > runtime check > review) and the registry of every check.

- When a review finding repeats a past one, a fix round or follow-up PR happens, or the user corrects an agent, ask what check would have failed before the commit, and open an issue labelled `guardrail` (body template in `docs/guardrails.md`). Do this without being asked.
- Do not answer a mistake by adding a sentence to this file or to an agent definition when a lint, a test or a type could catch it instead.
- A ticket that implements a guardrail adds its registry row and rewrites the prose rule it replaces to point at the check.
- ADR amendment bookkeeping (markers, back-links, restatements, phrase lists, open items) is closed for growth (ADR-0068): a slip there is fixed in review and recorded as an occurrence on the `guardrail` issue of the nearest existing check (closed ones included), with no new issue; the normal procedure applies only if it let a wrong *statement* reach `main`, not for a missing marker alone.

## Where things live

- `CONTEXT.md`: domain vocabulary. Name types, functions and tests with its terms.
- `docs/adr/`: accepted decisions.
- `docs/agents/`: how agents consume the domain docs and the issue tracker.
- `rulesets/`: game rules (`.md` spec and `.yaml` encoding).
