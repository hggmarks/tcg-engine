# A back-link line stands under the title

Amended by ADR-0066: its out-of-scope "checking that every test a registry row names exists" is done (marked where the clause stands).

Builds on ADR-0053 (*The ADR back-link test*), ADR-0058 (an amended clause keeps its text) and ADR-0062 (amendments are linked both ways). Guardrail #156, from PR #155 (guardrail #147): the back-link line that ADR-0062 added to ADR-0053 was first appended at the end of the file, where ADR-0059, ADR-0060 and ADR-0061 had put theirs among the top lines under the title (the "top `Amended by ADR-X:` line" of ADR-0062). It was moved in a cleanup round before the merge.

**Decision.** A **Top Back-Link Line** is a line that, once its leading `*` characters are stripped (so `**Amended by ADR-NNNN:**` and `*Amended by ADR-NNNN: ...*` count), begins `Amended by ADR-` or `Superseded by ADR-`. A line that begins `*(Amended by` is an inline marker, an indented line is not at the top, and a sentence that only mentions the words is not a back-link. The **top block** of an ADR starts at its title (line 1) and holds the lines that follow while each is blank or a Top Back-Link Line; it ends at the first other line, for example the first paragraph of the body or an `Amends` sentence. A new Top Back-Link Line stands in the top block, not below it.

**Only new lines are checked.** Once merged, a misplaced line cannot be moved: the check of guardrail #135 (ADR-0058) fails a line that was moved or reworded against the merge base. So the placement is checked before the merge, on the lines of the PR only. A line is new when its text with the markers removed and its whitespace collapsed (the normalisation of ADR-0058, so an old line that gains a nested marker is the same line) equals that of no line of the file at the merge base; a new ADR has no base, and every line of it is new. Old ADRs keep their trailing lines (ADR-0004, ADR-0016, ADR-0053's three trailing ones), so the check needs no allowlist and no backfill.

**The check.** `misplaced_back_link_lines(base, head)` in `tests/adr_back_links.rs` is a pure function over the two texts, tested on fixed texts. The real test, `every_new_back_link_line_stands_under_the_title`, runs over every ADR against the merge base `every_existing_adr_keeps_the_text_of_its_lines` uses (`git merge-base HEAD origin/main`, or `main`), through one shared function, and skips visibly in the same way without a merge base (CI fetches the history and a step before the tests fails when there is none). A failure names the file and the line.

**The guardrail.** `docs/guardrails.md` gets a registry row (layer 3) and `CLAUDE.md`'s amendment bullet says the `Amended by ADR-NNNN:` line goes under the older ADR's title, pointing at the check.

**Conflicts, amended in place.** None. ADR-0053, ADR-0058 and ADR-0062 say where a back-link line is checked for, and what may change in an existing line; none says where a new line goes. ADR-0058's rule that an existing line is never moved is why only new lines are checked.

**Out of scope, by design.** Moving or reordering the old trailing back-links, checking the order of the lines inside the top block, and checking that every test a registry row names exists (#157) *(Amended by ADR-0066: it is done, `every_test_a_registry_row_names_exists`)*.

**Status**: accepted
