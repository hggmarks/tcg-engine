#!/usr/bin/env bash
# The fixtures of review-verdict.sh (guardrail #175). Each calls the script on literal comments and
# compares its exit code and its whole output as fixed strings. The `lint` workflow runs this file;
# by hand:
#   bash .github/scripts/review-verdict.test.sh
set -uo pipefail

verdict="$(cd "$(dirname "$0")" && pwd)/review-verdict.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

HEAD_SHA=04df241a9c3b7e5f2d8a6c1b0e9f8d7c6b5a4e3f
OLD_SHA=9c8c2606b77bdc4e1a6b5535939a3d6a07a693fd
HEAD7=04df241
OLD7=9c8c260

NO_VERDICT='pending No review verdict on this PR yet'
UNREADABLE='pending The last review verdict is not readable'
OTHER_HEAD="pending The last verdict covers $OLD7, not the head $HEAD7"
SUCCESS="success READY TO MERGE at $HEAD7"
FAILURE="failure CHANGES NEEDED at $HEAD7"
CLEANUPS_STATE="pending READY AFTER CLEANUPS at $HEAD7: cleanups are still to be pushed"
LISTS_CLEANUPS="pending READY TO MERGE at $HEAD7, but the comment lists cleanups"
USAGE='usage: review-verdict.sh <head-sha> <comments-file>'

# The marker line that ends a review comment: marker <verdict> <sha>.
marker() { printf '<!-- review-verdict: %s @ %s -->' "$1" "$2"; }
READY=$(marker 'READY TO MERGE' "$HEAD_SHA")
AFTER=$(marker 'READY AFTER CLEANUPS' "$HEAD_SHA")
CHANGES=$(marker 'CHANGES NEEDED' "$HEAD_SHA")

# The lines of a text, each ended by a newline.
lines() { printf '%s\n' "$@"; }

# Writes the comments file: each argument is one comment body, oldest first, base64 on its own line
# as `gh api --jq '.[].body | @base64'` prints it.
comments() {
  local body
  : >"$tmp/comments"
  for body in "$@"; do
    printf '%s' "$body" | base64 -w0 >>"$tmp/comments"
    printf '\n' >>"$tmp/comments"
  done
}

# Calls the script with exactly these arguments and sets `status` and `output` (stdout and stderr).
call() {
  output=$(bash "$verdict" "$@" 2>&1)
  status=$?
}

# Runs the script for the head on these comment bodies.
run() {
  comments "$@"
  call "$HEAD_SHA" "$tmp/comments"
}

# expect <exit code> <output line>...
expect() {
  local code=$1 wanted
  shift
  wanted=$(lines "$@")
  if [ "$status" != "$code" ]; then
    echo "  exit code: expected $code, got $status"
    failed=1
  fi
  if [ "$output" != "$wanted" ]; then
    echo "  expected output:"
    printf '%s\n' "$wanted" | sed 's/^/    /'
    echo "  got:"
    printf '%s\n' "$output" | sed 's/^/    /'
    failed=1
  fi
}

ready_to_merge_at_the_head_is_success() {
  local body
  body=$(lines '**READY TO MERGE**' '' '## Gate' '' '| Command | Result |' '| `cargo test` | pass |' '' \
    '## Guardrail candidates' 'None.' '' "$READY")
  run "$body"
  expect 0 "$SUCCESS"

  # A GitHub body has CRLF line ends.
  run "${body//$'\n'/$'\r\n'}"
  expect 0 "$SUCCESS"

  run "$READY"
  expect 0 "$SUCCESS"
}

ready_after_cleanups_is_pending() {
  run "$(lines '**READY AFTER CLEANUPS**' '' '## Non-blocking' '- A name.' '' "$AFTER")"
  expect 0 "$CLEANUPS_STATE"

  # The state alone keeps it pending, whatever the comment lists.
  run "$AFTER"
  expect 0 "$CLEANUPS_STATE"
}

ready_to_merge_with_a_cleanup_heading_is_pending() {
  local heading body
  for heading in '## Non-blocking' '### Non-blocking suggestions' \
    "## Non-blocking: the self-play time budget's margin on CI" '## Cleanups' \
    '### non-blocking suggestions' '# CLEANUP' '###### Cleanup before the merge' $'##\tNon-Blocking' \
    '   ## Non-blocking' '##  Non-blocking' '## **Non-blocking**' '## Non blocking' '## Nonblocking' \
    '## Clean-ups' '## Clean up'; do
    body=$(lines '**READY TO MERGE**' '' "$heading" '- A name.' '' "$READY")
    run "$body"
    expect 0 "$LISTS_CLEANUPS"
    run "${body//$'\n'/$'\r\n'}"
    expect 0 "$LISTS_CLEANUPS"
  done

  # After a line that ends in a backslash.
  run "$(lines 'A path ends in \' '## Non-blocking' "$READY")"
  expect 0 "$LISTS_CLEANUPS"

  # On the first line, and on the last line, after the marker.
  run "$(lines '## Non-blocking' '- A name.' "$READY")"
  expect 0 "$LISTS_CLEANUPS"
  run "$(lines "$READY" '' '## Non-blocking')"
  expect 0 "$LISTS_CLEANUPS"
}

a_bullet_about_non_blocking_items_is_not_a_heading() {
  local line
  for line in '- **Non-blocking 1: fixed.**' 'Non-blocking: none.' '**Cleanups**' \
    '##Non-blocking' '####### Non-blocking' '## Earlier non-blocking items, all fixed' \
    '## Blocking' 'See the ## Non-blocking heading of the first review.' \
    '    ## Non-blocking'; do
    run "$(lines '**READY TO MERGE**' '' "$line" '' "$READY")"
    expect 0 "$SUCCESS"
  done
}

a_cleanup_heading_of_an_earlier_comment_is_ignored() {
  local first
  first=$(lines '## Non-blocking' '- A name.' '' "$(marker 'READY AFTER CLEANUPS' "$OLD_SHA")")
  run "$first" "$(lines '**READY TO MERGE**' '- **Non-blocking 1: fixed.**' '' "$READY")"
  expect 0 "$SUCCESS"

  run "$(lines '## Cleanups' '- A name.')" "$READY"
  expect 0 "$SUCCESS"
}

the_last_verdict_wins() {
  run "$READY" "$CHANGES"
  expect 0 "$FAILURE"

  run "$CHANGES" "$READY"
  expect 0 "$SUCCESS"

  run "$READY" "$AFTER"
  expect 0 "$CLEANUPS_STATE"

  run "$(marker 'CHANGES NEEDED' "$OLD_SHA")" "$AFTER" "$READY"
  expect 0 "$SUCCESS"

  # A last line that has no newline still counts.
  comments "$READY"
  printf '%s' "$CHANGES" | base64 -w0 >>"$tmp/comments"
  call "$HEAD_SHA" "$tmp/comments"
  expect 0 "$FAILURE"
}

a_later_comment_without_a_verdict_changes_nothing() {
  # Characters that a shell or printf would act on, an empty body, and a cleanup heading that no
  # verdict goes with.
  local reply
  reply=$(lines 'Fixed `a` in "$(exit 3)" at ${HEAD} with 100% %s \n.' "it's done; review-verdict is green")

  run "$READY" "$reply" '' "$(lines '## Non-blocking' '- Fixed.')"
  expect 0 "$SUCCESS"

  run "$CHANGES" "$reply" ''
  expect 0 "$FAILURE"
}

the_last_marker_of_a_comment_is_its_verdict() {
  run "$(lines "The earlier review said $CHANGES" '' "$READY")"
  expect 0 "$SUCCESS"

  run "$(lines "The earlier review said $READY" '' "$CHANGES")"
  expect 0 "$FAILURE"

  # Two markers on one line.
  run "$CHANGES $READY"
  expect 0 "$SUCCESS"
  run "$READY $CHANGES"
  expect 0 "$FAILURE"
}

no_comment_is_pending() {
  run
  expect 0 "$NO_VERDICT"

  run 'Looks good.' '' 'READY TO MERGE'
  expect 0 "$NO_VERDICT"
}

changes_needed_at_the_head_is_failure() {
  run "$(lines '**CHANGES NEEDED**' '' '## Blocking' '- A bug.' '' "$CHANGES")"
  expect 0 "$FAILURE"

  # Listed cleanups do not turn a failure into pending.
  run "$(lines '## Non-blocking' '- A name.' '' "$CHANGES")"
  expect 0 "$FAILURE"
}

a_verdict_for_another_head_is_pending() {
  local state
  for state in 'READY TO MERGE' 'READY AFTER CLEANUPS' 'CHANGES NEEDED'; do
    run "$(marker "$state" "$OLD_SHA")"
    expect 0 "$OTHER_HEAD"
  done

  run "$(lines '## Non-blocking' '- A name.' '' "$(marker 'READY TO MERGE' "$OLD_SHA")")"
  expect 0 "$OTHER_HEAD"
}

an_unreadable_marker_after_a_ready_is_pending() {
  local bad
  for bad in \
    "$(marker 'READY TO MERG' "$HEAD_SHA")" \
    "$(marker 'CHANGE NEEDED' "$HEAD_SHA")" \
    "$(marker 'NOT READY TO MERGE' "$HEAD_SHA")" \
    "$(marker 'ready to merge' "$HEAD_SHA")" \
    "$(marker 'CHANGES NEEDED' "$HEAD7")" \
    "$(marker 'CHANGES NEEDED' "${HEAD_SHA}0")" \
    "$(marker 'CHANGES NEEDED' "${HEAD_SHA^^}")" \
    "<!-- review-verdict: CHANGES NEEDED @ $HEAD_SHA" \
    "<!-- review-verdict:CHANGES NEEDED @ $HEAD_SHA -->" \
    '<!-- review-verdict: -->' \
    "<!--review-verdict: CHANGES NEEDED @ $HEAD_SHA -->" \
    "<!--  review-verdict: CHANGES NEEDED @ $HEAD_SHA -->" \
    $'<!--\n'"review-verdict: CHANGES NEEDED @ $HEAD_SHA -->" \
    "<!-- review-verdict : CHANGES NEEDED @ $HEAD_SHA -->" \
    "<!-- Review-Verdict: CHANGES NEEDED @ $HEAD_SHA -->" \
    "<!-- review verdict: CHANGES NEEDED @ $HEAD_SHA -->" \
    "<!-- review_verdict: CHANGES NEEDED @ $HEAD_SHA -->" \
    "<!-- reviewverdict: CHANGES NEEDED @ $HEAD_SHA -->"; do
    run "$READY" "$bad"
    expect 0 "$UNREADABLE"

    # The same, after a readable marker of the same comment.
    run "$(lines "$READY" "$bad")"
    expect 0 "$UNREADABLE"
  done
}

a_comment_line_that_is_not_base64_exits_2() {
  local bad
  # Skipping such a line would leave the READY before it green. A character outside the alphabet,
  # and a text cut short.
  for bad in 'not base64!' 'YWJjZ'; do
    comments "$READY"
    printf '%s\n' "$bad" >>"$tmp/comments"
    call "$HEAD_SHA" "$tmp/comments"
    expect 2 "error: line 2 of $tmp/comments is not base64"

    # Also when a readable verdict follows it.
    printf '%s' "$READY" | base64 -w0 >>"$tmp/comments"
    printf '\n' >>"$tmp/comments"
    call "$HEAD_SHA" "$tmp/comments"
    expect 2 "error: line 2 of $tmp/comments is not base64"
  done
}

wrong_use_exits_2() {
  comments "$READY"

  call
  expect 2 "$USAGE"
  call "$HEAD_SHA"
  expect 2 "$USAGE"
  call "$HEAD_SHA" "$tmp/comments" extra
  expect 2 "$USAGE"

  call "$HEAD_SHA" "$tmp/no-such-comments"
  expect 2 "error: no such file: $tmp/no-such-comments"

  local head
  for head in '' "$HEAD7" "${HEAD_SHA}0" "${HEAD_SHA^^}" "${HEAD_SHA%?}g" 'null'; do
    call "$head" "$tmp/comments"
    expect 2 "error: not a head sha: $head"
  done
}

fixtures=(
  ready_to_merge_at_the_head_is_success
  ready_after_cleanups_is_pending
  ready_to_merge_with_a_cleanup_heading_is_pending
  a_bullet_about_non_blocking_items_is_not_a_heading
  a_cleanup_heading_of_an_earlier_comment_is_ignored
  the_last_verdict_wins
  a_later_comment_without_a_verdict_changes_nothing
  the_last_marker_of_a_comment_is_its_verdict
  no_comment_is_pending
  changes_needed_at_the_head_is_failure
  a_verdict_for_another_head_is_pending
  an_unreadable_marker_after_a_ready_is_pending
  a_comment_line_that_is_not_base64_exits_2
  wrong_use_exits_2
)

failures=0
for fixture in "${fixtures[@]}"; do
  failed=0
  "$fixture"
  if [ "$failed" -eq 0 ]; then
    echo "ok   $fixture"
  else
    echo "FAIL $fixture"
    failures=$((failures + 1))
  fi
done

echo "${#fixtures[@]} fixtures, $failures failed"
[ "$failures" -eq 0 ]
