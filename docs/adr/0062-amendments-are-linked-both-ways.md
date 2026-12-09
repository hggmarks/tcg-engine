# Amendments are linked both ways

Amended by ADR-0068: "together say that an amendment is linked both ways" is now two rules and a third, for an implemented guardrail (marked where the clause stands).

Amended by ADR-0067: its out-of-scope "the `CONTEXT.md` check (#148)" is done (marked where the clause stands).

Amends ADR-0053 (*The ADR back-link test*: the rule had one direction).

**Decision.** Guardrail #147. ADR-0053's test checked one direction: an ADR that states it amends ADR-N has its `Amended by` line in ADR-N. The reverse was in review only: an ADR-N that carries `Amended by ADR-X` whose ADR-X does not state, in an `Amends` sentence, that it amends ADR-N (PR #145: ADR-0054 carried a back-link to ADR-0059, ADR-0059's sentence did not name it). `tests/adr_back_links.rs` gains the reverse, `every_back_link_is_named_in_its_amenders_amends_sentence`. It reuses `amended_by` (ADR-0053's rule, unchanged) as the forward relation. The citations of ADR-N are the numbers X in the forms `Amended by ADR-X`, `amended by ADR-X`, `Superseded by ADR-X` and `superseded by ADR-X`, at any marker depth and on the top `Amended by ADR-X:` line (`cited_amenders`). A pair (N, X) is **missing** (`missing_amends`) when `amended_by(text of X)` does not contain N; an X that is not an ADR file counts as missing. The test fails naming each pair.

**Self-citations.** A citation with X equal to N is not a back-link: the text of an ADR that describes the `Amended by ADR-N` line it adds to others cites itself, and nothing amends an ADR by itself. `missing_amends` skips it.

**The cutoff.** `FIRST_AMENDS_SENTENCE_ADR` is 53: a pair (N, X) with X below it is not checked. ADR-0053 introduced the `Amends` sentence rule; ADRs before it recorded their amendments in prose ("Conflicts, amended in place. ADR-0023 (...), ADR-0015 (...)") that the rule does not read, and the amendments are recorded there. Checking them found 122 pairs (141 with self-citations) among about 27 amenders: all real amendments, written before the rule existed. They are **grandfathered, not backfilled**: no appended `Amends` line, no ticket. From ADR-0053 on, an ADR that is cited as an amender names the ADR it amends in an `Amends` sentence.

**The allowlist.** `KNOWN_UNLINKED` in the test lists the pairs (N, X) with X from the cutoff on that are not linked and cannot be: the marker in ADR-N only cites ADR-X in passing, and an existing line is never reworded (guardrail #135, ADR-0058). Each entry has a `//` reason. The test also fails when an entry has become linked or never was missing (`a_linked_pair_on_the_known_unlinked_list_is_stale`), so the list only shrinks. It holds one pair: ADR-0058 quotes a marker that cites ADR-0054, written in a plain parenthesis, as an example of a marker form.

**The appended form.** When ADR-X really amends ADR-N and its `Amends` sentence missed it, the fix is a new paragraph appended to ADR-X (an existing line is never reworded): `Amends ADR-NNNN too: <the clause, one line>. (Missed in the original Amends sentence; found by guardrail #147.)` `amended_by` reads it as a sentence that begins with `Amends `. No pair needed it on the day of this ADR: the real gap of PR #145 (ADR-0054/ADR-0059) was fixed in that PR, and the only remaining pair is the allowlisted one.

**The guardrail.** `docs/guardrails.md` gets a registry row (layer 3) and `CLAUDE.md`'s amendment bullet points at the check. `every_amended_adr_carries_its_back_link` (forward) and the new test (reverse) together say that an amendment is linked both ways from ADR-0053 on. *(Amended by ADR-0068: a third rule, guardrail #162: an older ADR that names an implemented guardrail in an out-of-scope clause carries `Amended by` the ADR that implements it)*

**Conflicts, amended in place.** ADR-0053 (*The ADR back-link test*: the check had only the forward direction, now it has a reverse) carries an `Amended by ADR-0062:` line and a marker where the clause stands. ADR-0058's statements about the same file (the second half, the old rule unchanged) stay true. No ruleset, catalog or engine change.

**Out of scope, by design.** Any change to ADR-0053's forward rule or to the form of an `Amends` sentence, rewording an existing line, backfilling the ADRs before ADR-0053, and the `CONTEXT.md` check (#148) *(Amended by ADR-0067: it is done, `context_md_keeps_the_text_of_its_marked_lines`)*.

**Status**: accepted
