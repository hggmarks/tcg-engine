# Guardrails

A rule written only in prose is the weakest kind: an agent or a person forgets it, and a reviewer has to catch it again every time. This file holds the procedure that turns each repeated mistake into a check, and the registry of every check that exists.

## The trust pyramid

Catch a mistake at the lowest layer that can catch it. The lower the layer, the earlier and the more certainly the mistake is stopped:

1. **Repository constraint**: the mistake cannot be written. A type, a crate boundary, a missing dependency, `forbid`, a profile setting.
2. **Static analysis**: the mistake fails `cargo clippy`. A lint in `[workspace.lints]`, a `#![deny(...)]` at a crate root, `disallowed-types` or `disallowed-methods` in the root `clippy.toml`.
3. **Test**: the mistake fails `cargo test`. An architecture test that reads files (`Cargo.toml`, `src/`, `docs/`), a pin, a mutant test.
4. **Runtime check**: the mistake fails a run. A self-play Invariant, a CI status (`review-verdict`).
5. **Review**: a reviewer catches it. Only for what no layer above can express; the registry says why.

## The procedure

**When.** Any of these is a trigger:
- a review finding (blocking or not) of a kind that has happened before, or that a check could plainly have caught;
- a fix round, a follow-up PR or a revert;
- the user correcting an agent;
- a rule that `CLAUDE.md`, an ADR or an agent definition states and that is enforced only "in review".

**What.** Ask: *what check would have failed before the commit?* Then:
1. Search this registry and the open issues labelled `guardrail`. If the guardrail exists and failed to catch the mistake, the check is too weak: say so on its issue or open one.
2. Otherwise open an issue labelled `guardrail` with the body below. Do not add another sentence of prose to `CLAUDE.md` or to an agent definition instead: prose is the layer this procedure replaces.
3. The issue is implemented by a ticket (see *Who implements it*). That ticket adds a row to the registry and rewrites the prose rule it replaces to point at the check (for example, moving a row of `CLAUDE.md`'s determinism table from "documented, enforced in review" to the lint).

```markdown
## Mistake
<what went wrong, with links: PR, review comment, ticket>

## Occurrences
- <PR or session, date>

## Proposed check
<layer (1–5), mechanism, where it lives, and the cheapest form that would have failed>

## Cost and false positives
<what it costs to run; what legitimate code it could reject>
```

**Who implements it.**
- A second occurrence within a phase: the orchestrator adds the guardrail to the scope of the next not-yet-started ticket of the current roadmap that touches the same area, and links the issue.
- Otherwise: the first ticket of the next phase (its known-gaps ticket) implements every open `guardrail` issue. A checkpoint does not close while a `guardrail` issue has no ticket.

## Registry

| Guardrail | Layer | Enforced by | Origin |
|---|---|---|---|
| No `HashMap`/`HashSet` | 2 | `clippy.toml` `disallowed-types` | Determinism, from the start |
| No wall-clock time, threads or environment access | 2 | `clippy.toml` `disallowed-methods` | Determinism, from the start |
| No floating point arithmetic | 2 | `clippy::float_arithmetic` in `[workspace.lints]` | Determinism, from the start |
| No `unsafe` | 1 | `unsafe_code = "forbid"` in `[workspace.lints]` | From the start |
| Overflow checks in every profile | 1 | `overflow-checks = true` in each `[profile.*]` | From the start |
| An `allow` or `expect` states its reason | 2 | `clippy::allow_attributes_without_reason` | From the start |
| Frozen rulesets, pins, Golden Games, snapshots and Golden Records stay byte-identical | 3 | the pin comparisons, the snapshot tests, the Golden Record test (`each_golden_record_reads_writes_back_byte_identical_and_replays_to_its_golden_trace`, ADR-0055), and the Content Hash of each shipped ruleset and catalog file (`the_content_hash_of_each_shipped_ruleset_and_catalog_is_pinned`, ADR-0054) | ADR-0022, ADR-0037, ADR-0041 |
| A PR is merged only when the last verdict is READY TO MERGE for its head | 4 | `.github/workflows/review-verdict.yml`, a required status | PR #92 (pushed after merge, needed PR #93), PR #118 (merged on CHANGES NEEDED, needed PR #119) |
| Every ADR an ADR amends carries its `Amended by` back-link | 3 | `tests/adr_back_links.rs` (`every_amended_adr_carries_its_back_link`; the rule is in ADR-0053) | [46]–[49]: four fix rounds, each for an unmarked amendment |
| Every `Amended by ADR-X` (or `Superseded by ADR-X`) in ADR-N is named in ADR-X's `Amends` sentence (the reverse of the row above), for the ADRs cited as amenders from ADR-0053 on, with a short allowlist that only shrinks (#147) | 3 | `tests/adr_back_links.rs` (`every_back_link_is_named_in_its_amenders_amends_sentence`; fixtures `a_back_link_whose_amender_does_not_name_it_is_named`, `a_back_link_named_in_the_amends_sentence_is_not_missing`, `a_nested_or_top_line_back_link_is_a_citation`, `a_superseded_by_marker_is_a_citation`, `an_adr_named_only_in_parentheses_does_not_link_the_back_link`, `a_back_link_to_a_missing_adr_is_named`, `a_self_citation_is_not_a_back_link`, `an_amender_before_the_amends_sentence_rule_is_not_checked`, `checked_citations_leave_out_self_citations_and_amenders_below_the_cutoff`, `a_linked_pair_on_the_known_unlinked_list_is_stale`) (ADR-0062) | PR #145: ADR-0054 carried a back-link its amender did not name |
| No panics in the engine, the loader, the wire crate and the wasm crate (`unwrap`, `expect`, `panic`, `unreachable`, indexing, unchecked arithmetic) | 2 | `#![deny(clippy::unwrap_used, ..)]` in `src/lib.rs`, `crates/tcg-loader/src/lib.rs`, `crates/tcg-wire/src/lib.rs` and `crates/tcg-wasm/src/lib.rs` (ADR-0055, ADR-0060), and the `allow-*-in-tests` options of the root `clippy.toml` (ADR-0053) | `CLAUDE.md` rule enforced only in review |
| The engine has no dependency and no I/O | 2, 3 | `tests/architecture.rs` (`the_engine_has_no_dependency`, `the_engine_source_names_no_std_io`) and `clippy::print_stdout`, `clippy::print_stderr`, `clippy::dbg_macro` denied at the crate roots of `tcg-engine`, `tcg-loader`, `tcg-wire` and `tcg-wasm` (ADR-0053, ADR-0055, ADR-0060) | `CLAUDE.md` rule enforced only in review; Phase I's "no serde, no hash" |
| A `from_item_below` names a declared param | 3 | `CatalogErrorKind::FromItemBelowNamesNoDeclaredParam`, a catalog load error (ADR-0053) | ADR-0051's known limit |
| Swapping two adjacent checks of a first-error-wins chain fails a test (#131) | 3 | a table test with a row per adjacent pair, both failing, in `crates/tcg-loader/tests/wire_error_order.rs`: `stage_1_of_a_game_record_reports_the_earlier_of_each_adjacent_pair_of_children`, `stage_1_of_an_action_reports_the_earlier_of_each_adjacent_pair_of_children`, `stage_1_of_an_observed_step_reports_the_earlier_of_each_adjacent_pair_of_children`, `stage_1_of_an_observed_action_reports_the_earlier_of_each_adjacent_pair_of_children`, `stage_1_of_a_session_error_reports_the_earlier_of_each_adjacent_pair_of_children` (ADR-0060), `an_object_of_a_game_record_reports_kind_then_duplicate_then_unknown_then_missing_then_values`, `an_object_of_an_action_reports_kind_then_duplicate_then_unknown_then_missing_then_values`, `an_object_of_an_observed_step_reports_kind_then_duplicate_then_unknown_then_missing_then_values`, `an_object_of_an_observed_action_reports_kind_then_duplicate_then_unknown_then_missing_then_values`, `an_object_of_a_session_error_reports_kind_then_duplicate_then_unknown_then_missing_then_values` (ADR-0060), `stage_2_of_a_game_record_reports_the_earlier_of_each_adjacent_pair_of_checks`, `stage_2_of_an_observed_step_reports_the_earlier_of_each_adjacent_pair_of_checks`, `the_outcome_is_checked_against_the_players_so_an_invalid_player_order_hides_it`, and the four kind-coverage tests `every_kind_of_a_game_record_and_an_action_is_reached_by_a_generated_row_or_pinned_elsewhere`, `every_kind_of_an_observed_step_is_reached_by_a_generated_row_or_pinned_elsewhere`, `every_kind_of_an_observed_action_is_reached_by_a_generated_row_or_pinned_elsewhere` and `every_kind_of_a_session_error_is_reached_by_a_generated_row_or_pinned_elsewhere` (ADR-0060), which check that a kind pinned elsewhere is named in code by an existing test, not that the test pins its field order, `replay_reports_the_earlier_of_each_adjacent_pair_of_identity_checks` (`crates/tcg-selfplay/tests/selfplay/record_and_replay.rs`) and `the_first_undeclared_from_item_below_in_card_effect_param_order_is_the_error` and `a_later_cards_field_error_is_returned_before_an_earlier_cards_undeclared_from_item_below` (`tests/card_catalog.rs`) (ADR-0057). That every one of these `#[test]` functions is named here, and every `*_KINDS` constant of the file in ADR-0057, is checked by `tests/guardrail_registry.rs` (`every_error_order_test_is_named_in_its_registry_row`, `every_kind_list_is_named_in_adr_0057`, ADR-0061, #146) | PRs #130, #133, #134 and #136: a swapped check order found in review each time |
| An amended ADR clause keeps its text: a line that existed gains only a marker (`*(Amended by ADR-NNNN: ...)*`) or nested markers inside a marker, at every depth; a reworded or deleted line, and a deleted or reworded marker at any depth, fail, naming the ADR file and the line (#135) | 3 | `tests/adr_back_links.rs` (`every_existing_adr_keeps_the_text_of_its_lines`, over each ADR against `git merge-base HEAD origin/main`, or `main`; its fixture tests `a_reworded_line_of_an_existing_adr_is_named`, `a_deleted_line_of_an_existing_adr_is_named`, `a_deleted_marker_of_an_existing_line_is_named`, `a_reworded_marker_is_named`, `a_deleted_nested_marker_is_named`, `a_reworded_nested_marker_is_named`, `a_clause_that_gains_an_amended_by_marker_keeps_its_text`, `added_lines_whitespace_and_nested_markers_are_free`). CI fetches the whole history and a step before the tests requires a merge base, so the test cannot skip there (ADR-0058) | PR #134: ADR-0019:7 "plain in-memory value" reworded in place |
| An open item an ADR names is amended when a later ADR decides it: the registry entry `ADR-NNNN: "<quote>" — decided by ADR-MMMM` needs `Amended by ADR-MMMM` in ADR-NNNN (#132) | 3 | `docs/adr/open-items.md` and `tests/adr_open_items.rs` (`every_decided_open_item_is_amended_in_its_adr`; fixtures `an_open_item_decided_by_an_adr_without_its_amended_by_line_is_named`, `an_open_item_decided_with_its_amended_by_line_passes`, `an_open_item_whose_quote_is_not_in_its_adr_is_named`, `a_malformed_or_unknown_registry_entry_is_named`) (ADR-0058). A new ADR that leaves an item open adds its bullet; one that decides an item adds `decided by` | PR #130: ADR-0004's "identifiable by version or hash" not amended by ADR-0054 |
| The `selfplay` test binary stays within a test-time budget | 4 | the CI job `selfplay-time-budget` of `.github/workflows/test.yml`, which runs `.github/scripts/selfplay-time-budget.sh` against `crates/tcg-selfplay/tests/selfplay-time-budget.txt`. Raising the budget needs an ADR (ADR-0058) | PR #137: the Duel observation subset x5.7, the binary 73.6 s to 531 s |
| An amended phrase is marked wherever it is restated: an ADR lists the phrases it amends in an `**Amended phrases.**` paragraph, and each occurrence in the docs, `CONTEXT.md`, `CLAUDE.md`, `README.md` and the doc comments of the sources sits in a paragraph with `Amended by ADR-<that ADR>` (#146) | 3 | `tests/adr_restatements.rs` (`every_restated_amended_phrase_is_marked`; fixtures `a_restated_amended_phrase_without_a_marker_is_reported`, `a_marker_in_the_paragraph_marks_a_restatement`, `a_marker_of_another_adr_does_not_mark_a_restatement`, `the_declaring_adr_is_not_a_restatement`, `the_phrase_matches_whatever_its_case`, `a_bare_doc_comment_line_ends_a_paragraph`, `a_table_row_is_its_own_paragraph`, `a_malformed_amended_phrase_line_is_reported`, `a_phrase_wrapped_across_lines_is_found`, `a_declared_phrase_missing_from_its_adr_is_reported`) (ADR-0061). A new ADR that amends a statement lists its phrase | Phase J: ADR-0059's "[60]" and ADR-0060's "`wasm-bindgen`" restated unmarked, PRs #150 and #151 |
| The first-error-wins registry row names every test of its table file, and ADR-0057 every kind list of it (#146, the narrow check of PR #151) | 3 | `tests/guardrail_registry.rs` (`every_error_order_test_is_named_in_its_registry_row`, `every_kind_list_is_named_in_adr_0057`; fixtures over a name that is only a prefix or a suffix of a longer identifier) (ADR-0061) | PR #151: `SESSION_ERROR_KINDS` and the Session Error tests named in neither |
| After the Game is created, a Local Game's Session Error message is a fixed text of its variant and holds no engine value; neither the session nor its JavaScript class implements `Debug` or `Display` (#152) | 1, 3 | the closed enum `PlayError` and `Fault` in `crates/tcg-wasm/src/session/play_error.rs`, the one place a Session Error is built after creation (layer 1), and the tests `the_play_code_builds_session_errors_only_through_play_error` and `a_local_game_does_not_implement_debug` (`crates/tcg-wasm/tests/local_game.rs`), `a_local_game_binding_does_not_implement_debug_or_display` (`crates/tcg-wasm/tests/bindings.rs`) and `every_fault_has_its_own_fixed_text` (unit test in `play_error.rs`) (ADR-0063). The Relabelled-twin test of the issue is not built: the type leaves a message nothing to depend on (ADR-0063) | PR #151: a `rejected` message was `rejection.to_string()` (Card Instance Ids) and `LocalGame` derived `Debug` |

## Still in review only

Each stays here until someone finds a check; the reason says why none exists yet.

| Rule | Why no check yet |
|---|---|
| Each amended clause is marked where it stands, on every clause the change makes false (not only the back-link, and not only that the old text is kept, #135, and not only the phrases an ADR lists, #146: those are checked) | a statement the change makes false and that holds none of the listed phrases (a paraphrase, a number, a signature) needs understanding the change |
| A test's assertion is as strong as its criterion (exact values, not `>= 1`) | candidate: mutation testing of the diff (`cargo mutants --in-diff`), being measured at #115's follow-up; it is not the check for the order of a chain, because it replaces bodies, operators and match arms and never swaps two statements (ADR-0057 uses tables for that) |
| Names use `CONTEXT.md` vocabulary | no mechanical test of meaning |
| Anything where order matters is a list (ADR-0004) | needs judgement about which orders matter |
