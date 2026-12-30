# The check page plays the Leader Ruleset

Amended by ADR-0091: the Human Seat sees its own damaged Life card (marked where the clauses stand).

Amended by ADR-0085: a Life card that a [Banish] hit sends to the trash is shown to the Human Seat (marked where the clause stands).

Amends ADR-0060 (the Local Game has tests over a second ruleset), ADR-0061 (the check page fetches the Leader Ruleset's files, the Node smoke test plays a Leader Game too and a test reads the page's files), ADR-0069 (its out-of-scope "moving the WASM check page off the Duel") and ADR-0081 (its out-of-scope "the check page and `tcg-wasm` ([71])"). Ticket [71] (#190) of the Phase L roadmap #187. No change to the session, the binding, the engine, the loader or the Wire Format, and no ruleset, catalog, deck, pin, Golden Game, Golden Record or digest changes.

**Decision.** The check page (`crates/tcg-wasm/www/`) and a second Node smoke test play the Leader Ruleset, the current phase's ruleset, so that the user can play each mechanic as it lands. The Local Game keeps its Duel tests, since a frozen ruleset is a stable base for the Session Errors, and gains Leader Games (`tests/local_game_leader.rs`): a Game to its end with a record that verifies, the opponent's attack answered with a block, a counter and a pass, an [Activate: Main] ability, and no Life card and no card of the opponent's Hand in any document of the Human Seat. *(Amended by ADR-0085: a Life card that a [Banish] hit sends to the trash is public, and the test allows exactly that move and asserts it happens.)* *(Amended by ADR-0091: the Human Seat also sees its own damaged Life card, and the test allows that move too.)* A situation is **found by a predicate** over the Human Seat's Observed Step in a fixed range of Seeds, never by a pinned Seed or Observed Card, so that the tests stay true while later tickets change the rules and the situation still exists. No test runs the page: an acceptance test reads `main.js` and `index.html`, checks that the four files the page fetches are the shipped Leader files and that neither text names the Duel, and starts a Local Game from them. The session and the binding take any ruleset as documents, so neither changes.

**Conflicts, amended in place.** ADR-0060 and ADR-0061 (their sentences that the Duel Ruleset is what is played, the Duel files the smoke test and the page are built from, and the page having no automated test), ADR-0069 and ADR-0081 (the check page is out of scope no more) carry an `Amended by ADR-0082:` line under their titles and a marker where each statement stands.

**Amended phrases.**
- ADR-0060: "the Duel Ruleset is played"
- ADR-0061: "the Duel Ruleset is played"
- ADR-0061: "Rust creates the binding from the shipped Duel files"
- ADR-0061: "It fetches the Duel files"
- ADR-0061: "The page has no automated test"
- ADR-0069: "moving the WASM check page off the Duel"
- ADR-0081: "the check page and `tcg-wasm` ([71])"

**Out of scope, by design.** A styled UI; client ergonomics of the Wire Format (an open item); a new method of the session; a JavaScript test framework or a test that runs the page; moving the Duel tests of the Local Game.

**Status**: accepted
