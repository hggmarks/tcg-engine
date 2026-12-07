# tcg-engine
A high-performance Trading Card Game runtime.

## Development

The toolchain is pinned in `rust-toolchain.toml` (Rust 1.95.0 with rustfmt, clippy and the `wasm32-unknown-unknown` target); rustup installs it on the first `cargo` call. Before opening a PR, run the gate:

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

The last line is the Node smoke test of the WASM Binding; it needs Node (24.11.1 in CI) and `wasm-bindgen-cli` at the version `crates/tcg-wasm/Cargo.toml` pins for `wasm-bindgen`, see `crates/tcg-wasm/README.md`. `cargo test --workspace` needs neither.

The determinism rules and how they are enforced are in `CLAUDE.md`.
