# The Liveness Check and the rebind placement matrix

Amended by ADR-0092: a ruleset without a `turn` section may list the Answers of its setup (marked where the clause stands).

Amends ADR-0066 (`OWNED_TEST_FILES` also lists `tests/liveness_calls.rs`).

Guardrail #178, from PR #177 (ticket [65]). `rulesets/formats.md` and ADR-0074 said a `rebind` outside a window action is refused, and `check_rebinds` refused only some of those cases: an action that opened a window and was also listed by it loaded, and resolving it left the Game stuck, with the Pass rejected, no Legal Action for the defender and no Terminal Outcome. The tests had one fixture per error kind, not one per documented case, and the 1,000-Seed runs play only shipped rulesets.

**The Liveness Check.** **Liveness** is this: in every GameState the Game is over, or the Deciding Player has at least one Legal Action and each listed Action is accepted. `tcg_selfplay::check_liveness(ruleset, decks, seed, max_steps)` plays up to `max_steps` Actions with the Uniform Random Policy and checks it in every GameState reached, the last one included. It reports a Self-Play Failure of an existing kind: a creation error, no Legal Action or a rejected Legal Action. It is bounded random play, so it samples: it proves nothing about a GameState it does not reach. The second half, that each listed Action is accepted, cannot fail today, because the Legal Action Listing keeps only what `transition` accepts (ADR-0018); it guards a future listing that does not.

**It is not an Invariant.** A bounded Game that has not ended is a success here, while self-play reports the Step Cap, and self-play already fails a stuck Game. What was missing is playing the rulesets the loader tests build, which needs no Invariant run and no new failure kind.

**Where it runs.** `assert_live` of `crates/tcg-loader/tests/common/liveness.rs` calls it over Seeds 0..2 for 30 steps. Each loader test file that creates or replays a Game calls `assert_live` where it builds its ruleset or creates the Game, or stands in the exempt list of `tests/liveness_calls.rs` with a reason. That test reads the source, against an honest mistake. For it, a file creates or replays a Game when it holds one of eight calls, and no other: `.create_game(` and `.replay(` of the engine; `play_game(`, `render_observed(` and `assert_replaying_the_record_reproduces(` of `crates/tcg-loader/tests/common/`; and `self_play(`, `self_play_observed(` and `verify_record(` of `tcg-selfplay`. A new helper must be added to that list, which stays in review. The two engine methods written as paths, `DeclarativeRuleset::create_game(` and `DeclarativeRuleset::replay(`, are not seen either. And it sees a file, not every ruleset of it.

**A ruleset without a `turn` section** has no Action and so is never live: nothing is ever listed, and only a Game that is over at creation passes. *(Amended by ADR-0092: with a `redraw` Setup Step the Answers to it are listed, and only a Game that is over when setup completes passes.)* The check is therefore not called on one.

**The placement matrix.** `crates/tcg-loader/tests/rebind.rs` generates the eight placements of one action that holds a `rebind`: listed by the Main phase or not, in the window's `opened_by` or not, in the window's `actions` or not. Exactly one loads, listed by the window alone, and passes the Liveness Check; the other seven are `RebindOutsideWindowAction` at the effect.

**What each one catches, measured.** With the `opens` clause of `check_rebinds` removed, the matrix fails, and `check_liveness` on `lunge_ruleset()` (opener and listed by the window) finds nothing (0 of 100 Seeds, up to 400 steps), because no phase lists `lunge`, so it never opens the window. With the phase check removed too, the PR #177 case (listed by Main, opener and listed by the window) is caught by Seeds 0..2 over 30 steps. The two complement each other: the matrix guards the load rule, and the Liveness Check catches a stuck Game that random play can reach.

**The second form of the issue is not built.** A reviewer-kept list of fixtures for each error kind would miss what the documentation itself forgot; a matrix enumerates. The other error kinds stay in review (`docs/guardrails.md`, *Still in review only*).

**Conflicts, amended in place.** ADR-0066 (the list of the owned test files).

**Amended phrases.** none

**Out of scope, by design.** Any change to the engine, the loader, `rulesets/` or `formats.md`, a matrix for another error kind, a new Invariant, and exhaustive state exploration.

**Status**: accepted
