# A Setup Step may ask a Player: the redraw

Amends ADR-0011 (that setup has no step that asks a Player and runs to its end inside Game creation), ADR-0012 (that the first Turn begins as the last part of Game creation, and that a Game without a `turn` accepts no Action), ADR-0014 (when the Win Conditions are judged during creation), ADR-0018 (the candidates of a pending decision, and that nothing is legal with no current Action Phase), ADR-0029 (the Observed Answer, and that the only shuffles happen in the creation trace), ADR-0033 (that only a Choice of a Resolution pauses, and what a Pending Decision, an Answer and a Paused Resolution hold), ADR-0055 (the shapes of an Answer), ADR-0056 (the decision kinds and the Observed Answer), ADR-0010 (that the Opening Position includes the start of the first Turn), ADR-0016, ADR-0023, ADR-0037 and ADR-0041 (when the win conditions are run), ADR-0027 (that a ruleset without a `turn` rejects every Action), ADR-0077 (that a ruleset without a `turn` section lists nothing), ADR-0083 (that the Win Conditions are judged at the end of Game creation) and ADR-0090 (the sources of a Paused Resolution and its mismatch, and that a pausing transition judges the win conditions as any other). Ticket [78] (#197) of the Phase L roadmap #187.

**Permission.** The Leader Ruleset follows rules in which each Player may redraw the opening hand once, before the Life cards are dealt. The YAML cannot say it: no setup step asks anybody. The ticket allows the one step below.

**The step.** `redraw: { player, from, to }` is a Setup Step that a ruleset opts into. For each selected Player in seat order the Game asks whether to redraw. On yes every card of `to` goes back onto `from`, one `CardMoved` each, the bottom card of `to` first; `from` is shuffled with the Game's Random State, one `ZoneShuffled`; and as many cards as were returned are drawn from the top of `from`. On no nothing happens. There is no `count` key: the number is the number of cards the Player holds. The question is asked even when `to` is empty, so that the trace does not depend on the zone's size. `from` is an ordered zone and `to` a declared one. The engine calls it a *redraw*; *mulligan* is the word of the Leader Ruleset's documents alone.

**Creation may pause.** `create_game` runs setup up to the first question and returns the Opening Position with a Pending Decision (`DecisionKind::Redraw`), `DecisionPending` as the last Event of the creation trace, no Turn, no phase and the starting Player active. The Answer is `Answer::Redraw(bool)`, listed `false` then `true`. Its transition is `DecisionAnswered`, the redraw's Events if any, and the rest of setup up to the next question or its end; at the end the first Turn begins as it did, in the same transition. A game that keeps every hand is the Game of the same ruleset without the step, with the same cards in the same places and the same Random State.

**Nothing is judged while setup waits.** The Win Conditions are evaluated once, at the end of the transition that completes setup, over that transition's Events and the state it produced. No trigger resolves in setup or in the start of the first Turn, as before.

**No setup failure surprises after the pause.** When creation pauses, `create_game` runs, on a copy that it throws away, the rest of setup with every remaining question answered no, and returns its `GameCreationError` if it fails. So a ruleset whose later setup draw cannot be met fails at creation, as before, and no Seed changes what fails. A redraw changes no zone's size, so a later step can differ after a yes only in a ruleset in which the identity of the cards in hand decides what setup reads; there the Answer is refused with `Rejection::SetupNotCompleted { step }` and the GameState is unchanged.

**The pause.** It reuses `PausedResolution` with the new `EffectSource::Setup { player }`, `at = EffectPath { branches: [], choice: <index of the setup step> }` and every other member empty or 0. No member was added, so the `Debug` lines of every frozen ruleset's pauses are unchanged, and `PausedResolution` is not wrapped in another enum. A pause whose source is `Setup` is `PausedEffectMismatch` when its step is not a `redraw`, when its path enters a branch, or when the `player` of the source is not the Deciding Player, whose hand the Answer would otherwise not be about.

**The wire and the observations.** The decision kind is `"redraw"`, the Answer and the Observed Answer `{ "kind": "redraw", "redraw": <bool> }`, additive under Format Version 1 (ADR-0074, ADR-0086). Every Viewer sees that a Player redrew; the Events of the redraw are the moves and the shuffle that every Viewer already reads by its own sight, so the opponent sees no card. `paused` is never observed.

**Rejected alternatives.** Creation taking the redraw choices as inputs would make a Player decide without the opening hand. A `redraw` action in the first Turn would let the Life cards be dealt first. A `count` key would let a ruleset redraw a number of cards nobody holds.

**Conflicts, amended in place.** ADR-0010, ADR-0011, ADR-0012, ADR-0014, ADR-0016, ADR-0018, ADR-0023, ADR-0027, ADR-0029, ADR-0033, ADR-0037, ADR-0041, ADR-0055, ADR-0056, ADR-0077, ADR-0083 and ADR-0090 carry an `Amended by ADR-0092:` line under their titles and a marker where each statement stands.

**Amended phrases.**
- ADR-0010: "the Opening Position includes the start of the first Turn"
- ADR-0011: "Two primitives exist"
- ADR-0012: "the first Turn begins as the last part of Game creation"
- ADR-0014: "at the end of Game creation (setup and the first Turn's automatic phases)"
- ADR-0018: "`Answer::Option(0..N)` of the Deciding Player"
- ADR-0018: "the Game has no current Action Phase"
- ADR-0023: "The win conditions still run once"
- ADR-0029: "the only shuffles happen there"
- ADR-0033: "Reaching a Choice ends the transition"
- ADR-0055: "`option`, `card`"
- ADR-0056: "`"option"` or `"card"`"
- ADR-0077: "only a Game that is over at creation passes"
- ADR-0090: "at the end of any other"

**Out of scope, by design.** Choosing who starts; an effect at the start of the Game (the Conformance Table's 5-2-1-5-1); any other setup step that asks; a redraw in a Turn.

**Status**: accepted
