# A marked CONTEXT.md line keeps its text

Builds on ADR-0058 (guardrail #135: an amended ADR clause keeps its text, its Markers and `changed_lines`) and ADR-0064 (the shared merge base). Guardrail #148, from PR #145 (ticket #141): the *Random State* entry of `CONTEXT.md` was reworded and given a marker in one change, which is #135's mistake in the vocabulary rather than in an ADR.

**Decision.** `CONTEXT.md` is checked against its text at the merge base (`git merge-base HEAD origin/main`, or `main`, the base `every_existing_adr_keeps_the_text_of_its_lines` uses, through one shared `merge_base` function), by `context_failures(base, head)` of `tests/adr_back_links.rs`, a pure function tested on literals. The real test is `context_md_keeps_the_text_of_its_marked_lines`; it skips visibly without a merge base (CI fetches the history and fails a step before the tests when there is none), as the ADR checks do, and asserts that the base holds at least 50 marked lines, so it cannot pass for finding none.

**Only marked lines are frozen.** `CONTEXT.md` is edited more freely than the ADRs: typo fixes, new examples, new entries, a reworded definition. A rule that forbade those would need an exception path for every edit, so the rule freezes only the lines that *carry a marker*, and every other line stays free, as does every new line without a marker.

A line **carries a marker** when it holds a standard Marker (ADR-0058: `(Amended by ADR-NNNN: ...)`, in either case, `Superseded by` too, nested, with its `*` emphasis), or when its text, with the standard Markers removed, still names `Amended by ADR-` or `Superseded by ADR-` (the first letter in either case) followed by a digit. The second kind is a marker written in another form, as `CONTEXT.md` has: `*Amended by ADR-0041: ...*` inside another parenthesis. The digit keeps a mention of the vocabulary free: the backticked `Amended by ADR-` of an entry, or `ADR-NNNN`. Each line is read alone.

Two failures, in this order, each naming `CONTEXT.md:<line>` and the text:
- (a) **a marked line was reworded or deleted**: a line of the base that carries a marker has no head line with the same text (the Markers removed, whitespace collapsed) whose standard Markers all survive (`markers_survive` of #135, at every depth). It is named by its line at the merge base. A line that carries a marker only in another form keeps that marker in its text, so for it the rule is raw identity, except that it may gain a standard Marker.
- (b) **a line was reworded and marked**: a line of the head that carries a marker has no base line with the same text. It is named by its line in the head. A new line that carries a marker is one (intended), and so is a line that gains a marker in another form, since that changes its text: the standard form is the way. A line that only gains a standard Marker, or a Marker that gains nested ones, passes, and a marked line may move.

Rewording a marked line and keeping its marker is both (a) and (b), two messages for one change. The threat model is an honest mistake: a marker whose parenthesis closes on a later line is left in the text (none exists), and a marker that names no `Amended by ADR-<digit>` is not one. A line that describes the standard form literally, with the opening parenthesis directly before `Amended by ADR-`, is read as a marker; the entries that describe the form do it in words.

**The guardrail.** `docs/guardrails.md` gets a registry row (layer 3) that names `context_md_keeps_the_text_of_its_marked_lines`, the check function `context_failures` and the fixtures `a_reworded_or_deleted_marked_context_line_is_named`, `a_context_line_reworded_and_marked_is_named`, `a_context_line_that_only_gains_a_marker_passes` and `unmarked_context_lines_are_free`. `CLAUDE.md`'s amendment bullet adds that the marked lines of `CONTEXT.md` keep their text. `CONTEXT.md` gets *Marked Context Line*.

**Conflicts, amended in place.** None. ADR-0058 says what an amended ADR clause may change and checks the files of `docs/adr/`; it says nothing of `CONTEXT.md`, which this adds beside it. The rule does not change any ADR's check.

**Out of scope, by design.** Freezing the unmarked lines of `CONTEXT.md`, an exception path for a deliberate rewrite (reword an entry by an amendment, with a marker where the clause stands), and a check that a changed line of `CONTEXT.md` has a marker at all (what an ADR changes in the vocabulary stays a judgement of review).

**Status**: accepted
