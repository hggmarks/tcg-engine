# The review verdict is green only when nothing is left to push

Guardrail #175. PR #173 got a READY TO MERGE verdict while a round of non-blocking cleanups was still planned: the `review-verdict` status went green, the PR was merged, and the cleanup commit was then pushed to the merged branch, so it needed the follow-up PR #174. The status said "mergeable" before the work on the branch was finished, and only prose said that nothing is pushed to a merged branch.

**Three verdicts.** A review comment ends with one of `READY TO MERGE`, `READY AFTER CLEANUPS` (nothing blocks, but commits are still to be pushed) and `CHANGES NEEDED`, each with the full SHA of the head it covers. The status is `success` only for `READY TO MERGE` at the head in a comment that lists no cleanup, `failure` for `CHANGES NEEDED` at the head, and `pending` otherwise. A marker is found loosely, by `<!--` and the words "review verdict" however they are spaced, joined or cased, and read strictly: one that is not exact is `pending` rather than skipped, which would leave an older `READY TO MERGE` standing. The rules are `.github/scripts/review-verdict.sh`, with their fixtures in `.github/scripts/review-verdict.test.sh`, which the required check `lint` runs.

**A cleanup is listed by a heading.** A Markdown heading of the verdict comment whose text starts with "non-blocking" or "cleanup", in any case, with or without the hyphen and after any punctuation such as bold, keeps a `READY TO MERGE` pending. A heading is what review comments already use, and it is told apart from the bullet with which a re-review answers an earlier item. A false alarm leaves the status pending until the comment is edited, which runs the workflow again.

**The repository deletes the branch of a merged PR** (`delete_branch_on_merge`, a setting, not in the tree), so a later push cannot add to a merged PR unnoticed.

**A run that fails posts `error`** on the head, in a last step of the workflow, so that an earlier green does not stand. The runs of one PR form a `concurrency` group that cancels none in progress: each reads the comments when it starts, so the last to run posts the current verdict.

**The check to require is the commit status `review-verdict`,** not the workflow's job, which is named `post-review-verdict` and succeeds whatever the verdict.

**No push wrapper.** The issue proposes, as an option, a script that pushes only when the PR is not merged. Reading the state and then pushing is the race that failed on PR #173, where both were one command chain, and a wrapper binds only who calls it.

**Limits.**
- A push after the branch is deleted creates a new branch that no PR tracks: the commit is still not on `main`, and shows only as a stray branch.
- A reviewer who lists a cleanup under another heading, or under none, passes.
- A comment that states a verdict without any marker is ignored.
- A run that cannot post at all, because the API is down, the job never starts or it is cancelled, leaves the head the status it had.
- A run for a comment uses the workflow and the script of `main`; a run for a push uses those of the PR.
- Branch protection does not require `review-verdict`, so the status does not stop a merge until the repository owner makes it required.

**Out of scope, by design.** A change of the repository's branch protection, and the deletion of the branches that merged PRs left before the setting.

**Status**: accepted
