# tcg-wasm

The Local Game (`session`) and its WASM Binding (`bindings`, ADR-0060 and ADR-0061): a Game in which one person plays the Human Seat against the Uniform Random Policy, callable from JavaScript with text only (Wire Format documents in and out, a thrown Session Error text on failure).

## The pinned tool

`wasm-bindgen-cli` must be exactly the version `crates/tcg-wasm/Cargo.toml` pins for the `wasm-bindgen` crate (`=0.2.130`); the tool refuses a binary built with another version. The toolchain (Rust 1.95.0 and the `wasm32-unknown-unknown` target) comes from `rust-toolchain.toml`.

```
cargo install wasm-bindgen-cli --version =0.2.130 --locked
```

## The check page

An unstyled static page, `crates/tcg-wasm/www/`, that plays the Leader Ruleset, the current phase's ruleset (ADR-0082): it shows the Human Seat's Observed GameState and Observed Events as text, the Observed Legal Actions as buttons, a *Concede* button (conceding is never a Legal Action, ADR-0093), and the Game Record at the end. A thrown text is shown as it is. No test runs it; `tests/local_game_leader.rs` checks that the files it fetches are the shipped Leader Ruleset, catalog and decks, and that a Local Game starts from them.

From the repository root:

```
cargo build -p tcg-wasm --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir crates/tcg-wasm/www/pkg target/wasm32-unknown-unknown/release/tcg_wasm.wasm
python3 -m http.server
```

Then open <http://localhost:8000/crates/tcg-wasm/www/>. The server must run from the repository root: the page fetches the Leader Ruleset's files from `rulesets/leader-ruleset/`. `www/pkg/` is generated and ignored by git.

## The Node smoke test

`tests/node_smoke.rs` plays two Games, a Duel and a Game of the Leader Ruleset, each to its Terminal Outcome through the JavaScript boundary under Node (24.11.1 in CI), through `wasm-bindgen-test-runner`, which `.cargo/config.toml` sets as the runner of the wasm32 target and which comes with `wasm-bindgen-cli`:

```
cargo test -p tcg-wasm --target wasm32-unknown-unknown --test node_smoke
```

`cargo test --workspace` does not run it and needs neither Node nor the CLI.

## The Local Game's tests

`tests/local_game.rs` plays the Duel Ruleset, a frozen ruleset and so a stable base for the Session Errors. `tests/local_game_leader.rs` plays the Leader Ruleset (ADR-0082) and finds each situation (a block, a counter, a pass, an [Activate: Main] ability) by what the Human Seat observes, over a range of Seeds, not by a pinned Seed.
