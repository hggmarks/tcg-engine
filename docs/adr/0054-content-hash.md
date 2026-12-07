# Content Hash

Amended by ADR-0059: the loader's wasm32 build is part of the gate.

Amends ADR-0004 (its consequence that ruleset and catalog be identifiable by version or hash, left open there), ADR-0019 (the Game Record's identities and Replay's checks), ADR-0008 (the loader computes a hash and fills the draft with it), ADR-0009 (`CatalogMeta`) and ADR-0007 (the definition's `Meta`). Ticket [52] (#124) of the Phase I roadmap #122. No ruleset, catalog, deck, pin, Golden Game or snapshot file changes.

**Decision.** A ruleset and a catalog are identified by their content, in memory, before any file format exists *(Amended by ADR-0055: the Game Record now has a Wire Format, which writes both hashes as 64 lowercase hexadecimal digits; a ruleset or catalog file still has none)*. The **Content Hash** is the SHA-256 of the exact bytes of the text the loader is given (`text.as_bytes()`): no trimming, no normalisation, no re-serialisation, not the file path. A comment or whitespace edit changes it, which is intended. A Deck List gets none, because a Game Record holds it by value.

**Who computes it.** Only `tcg-loader`, with `sha2` pinned to `=0.11.3` and `default-features = false` (pure Rust; `cargo build -p tcg-loader --target wasm32-unknown-unknown` passes *(Amended by ADR-0059: a checked fact then, now a line of the gate)*). The engine gets no dependency and never computes a hash: it holds an opaque `ContentHash([u8; 32])` (`src/content_hash.rs`; `Clone, Copy, Eq, Ord`, `Display` as 64 lowercase hex digits, `Debug` as `ContentHash(<hex>)`, `from_bytes`, `as_bytes`) in the definition's `Meta` and in `CatalogMeta`, copied unchecked by `validate`.

**A definition cannot skip it.** `MetaDraft::content_hash` and `CatalogMetaDraft::content_hash` are required, non-`Option` fields; `ContentHash` has no `Default` and the engine exposes no "empty" or "unhashed" constant. Whoever builds a draft supplies a hash. The loader's `parse_ruleset_draft` and `parse_card_catalog_draft` always fill it from the text, and `load_*` go through them, so the loader is the only path from text to a definition and a real load cannot omit it. A draft built by hand (an engine unit test, a code frontend) writes its own value; the tests use `ContentHash::from_bytes([0; 32])` or, to compare with a parsed draft, `tcg_loader::content_hash(text)`.

**The record and Replay.** `GameRecord` holds `ruleset_content_hash()` beside the ruleset id and version; the catalog's hash is read through `catalog().content_hash()`. `check_record_identities`, the first step of `replay`, checks in this order: ruleset id and version (`RulesetMismatch`, unchanged), the ruleset Content Hash (`RulesetContentHashMismatch { record, ruleset }`), the catalog identity (`CatalogMismatch`, unchanged in shape), the catalog Content Hash (`CatalogContentHashMismatch { record, ruleset }`), then creation and each Action. The catalog identity is now the catalog's ruleset id and version only, not whole-`CatalogMeta` equality, which would include the hash and report a text edit as an identity mismatch.

**Line endings.** The hash is of the bytes, so a CRLF checkout of a ruleset file is another file. `.gitattributes` therefore sets `rulesets/** text eol=lf`, so the pinned hashes hold on any checkout (the committed files are already LF; `git add --renormalize rulesets` changes nothing).

**Conflicts with older ADRs, amended in place.** ADR-0004 left "identifiable by version or hash" open; ADR-0019 said the record has no content hash and that a catalog with the same meta but other content is not detected, and listed two identity checks; ADR-0008 said the loader produces a plain draft and the engine does no hashing (the engine still does none; the draft gains the hash); ADR-0009 and ADR-0007 describe `CatalogMeta` and `Meta` without it. Each is marked where it stands.

**Out of scope.** Serialization and `tcg-wire` ([53]) *(done in ADR-0055)*, serde in the engine, hashing a canonical form of the parsed definition, hashing Deck Lists, and any ruleset file change.

**Status**: accepted

Amended by ADR-0055: the Wire Format of the Game Record writes both Content Hashes and reads them back without comparing them with a ruleset (Replay's checks above are unchanged); the clause "before any file format exists" is marked where it stands.
