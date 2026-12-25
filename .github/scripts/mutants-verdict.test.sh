#!/usr/bin/env bash
# The fixtures of mutants-verdict.sh (guardrail #179, ADR-0078). Each calls the script on literal
# texts and compares its exit code and its whole output as fixed strings. The CI job
# `mutants-verdict` runs this file before it trusts the verdict; by hand:
#   bash .github/scripts/mutants-verdict.test.sh
set -uo pipefail

verdict="$(cd "$(dirname "$0")" && pwd)/mutants-verdict.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Real mutant names of cargo-mutants 27.1.0, full of characters that are special in a regular
# expression or a shell pattern.
REBIND='src/ruleset_definition/validate.rs:1211:35: replace || with && in check_rebinds'
FACE="src/ruleset_definition/model.rs:295:9: replace Face::as_str -> &'static str with \"\""
HASH='src/content_hash.rs:20:9: replace ContentHash::as_bytes -> &[u8; 32] with Box::leak(Box::new([0; 32]))'
STAR='crates/tcg-loader/src/lib.rs:7:3: replace * with < in f'

NONE_SURVIVED='mutants-verdict: passed, no surviving mutant'
UNALLOWED='error: surviving mutants that the PR body does not allow. Add a test that fails on each, or paste its line under "## Allowed mutants" with a reason:'
NO_REASON='error: allowed mutant without a reason:'
STALE='warning: allowed mutant did not survive:'
UNCLOSED='warning: an HTML comment in the PR body is never closed; the rest of the body is ignored'

# The entry of the PR body for one mutant.
entry() { printf -- '- `%s` — %s' "$1" "$2"; }

# The lines of a text, each ended by a newline, as missed.txt and a PR body have them.
lines() { printf '%s\n' "$@"; }

# Runs the verdict on the two literal texts and sets `status` and `output` (stdout and stderr).
# missed.txt ends each of its lines with a newline; a PR body may lack the last one.
run() {
  printf '%s' "${1:+$1$'\n'}" >"$tmp/missed.txt"
  printf '%s' "$2" >"$tmp/body.md"
  output=$(bash "$verdict" "$tmp/missed.txt" "$tmp/body.md" 2>&1)
  status=$?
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

a_surviving_mutant_without_an_entry_fails() {
  run "$(lines "$REBIND")" ''
  expect 1 "$UNALLOWED" "$(entry "$REBIND" '<reason>')"

  # Only the survivor without an entry is listed.
  run "$(lines "$FACE" "$HASH" "$STAR")" "$(lines '## Allowed mutants' "$(entry "$HASH" 'equivalent')")"
  expect 1 "$UNALLOWED" "$(entry "$FACE" '<reason>')" "$(entry "$STAR" '<reason>')"

  # A missed.txt whose last line has no newline: the last survivor is still reported.
  printf '%s\n%s' "$REBIND" "$FACE" >"$tmp/missed.txt"
  printf '' >"$tmp/body.md"
  output=$(bash "$verdict" "$tmp/missed.txt" "$tmp/body.md" 2>&1)
  status=$?
  expect 1 "$UNALLOWED" "$(entry "$REBIND" '<reason>')" "$(entry "$FACE" '<reason>')"
}

a_surviving_mutant_allowed_with_a_reason_passes() {
  local missed body passed
  missed=$(lines "$REBIND" "$FACE" "$HASH" "$STAR")
  body=$(lines '## Summary' 'Some text.' '' '## Allowed mutants' '' \
    "$(entry "$REBIND" 'equivalent: the two conditions are never both true')" \
    "$(entry "$FACE" 'only a Display text')" \
    '### A subsection does not end the section' \
    "$(entry "$HASH" 'equivalent')" \
    "$(entry "$STAR" 'equivalent')" \
    '' '## Test plan' 'More text.')
  passed='mutants-verdict: passed, 4 surviving mutant(s), all allowed by the PR body'

  run "$missed" "$body"
  expect 0 "$passed"

  # A GitHub PR body has CRLF line ends.
  run "$missed" "${body//$'\n'/$'\r\n'}"
  expect 0 "$passed"
}

an_allowed_mutant_without_a_reason_fails() {
  local line
  # Nothing after the name, a separator with nothing after it, blanks only, the pasted line whose
  # placeholder was not replaced, a text that no ` — ` introduces, and a reason that the rendered
  # PR does not show.
  for line in "- \`$REBIND\`" "$(entry "$REBIND" '')" "$(entry "$REBIND" '   ')" \
    "$(entry "$REBIND" '<reason>')" "- \`$REBIND\` - equivalent" "- \`$REBIND\` equivalent" \
    "$(entry "$REBIND" '<!-- -->')" "$(entry "$REBIND" '<!-- equivalent --> ')"; do
    run "$(lines "$REBIND")" "$(lines '## Allowed mutants' "$line")"
    expect 1 "$NO_REASON $REBIND"

    run "$(lines "$REBIND")" "$(printf '## Allowed mutants\r\n%s\r\n' "$line")"
    expect 1 "$NO_REASON $REBIND"
  done
}

an_entry_outside_the_section_does_not_allow() {
  run "$(lines "$REBIND")" "$(lines "$(entry "$REBIND" 'equivalent')" '' '## Allowed mutants' 'None.')"
  expect 1 "$UNALLOWED" "$(entry "$REBIND" '<reason>')"

  run "$(lines "$REBIND")" "$(lines '## Allowed mutants' 'None.' '' '## Notes' "$(entry "$REBIND" 'equivalent')")"
  expect 1 "$UNALLOWED" "$(entry "$REBIND" '<reason>')"

  run "$(lines "$REBIND")" "$(lines '## Summary' "$(entry "$REBIND" 'equivalent')")"
  expect 1 "$UNALLOWED" "$(entry "$REBIND" '<reason>')"
}

an_entry_inside_an_html_comment_does_not_allow() {
  local listed
  listed=$(entry "$REBIND" '<reason>')

  # On one line.
  run "$(lines "$REBIND")" "$(lines '## Allowed mutants' "<!-- $(entry "$REBIND" 'equivalent') -->")"
  expect 1 "$UNALLOWED" "$listed"

  # On lines of their own, with LF and with CRLF line ends.
  local body
  body=$(lines '## Allowed mutants' '<!--' "$(entry "$REBIND" 'equivalent')" '-->')
  run "$(lines "$REBIND")" "$body"
  expect 1 "$UNALLOWED" "$listed"
  run "$(lines "$REBIND")" "${body//$'\n'/$'\r\n'}"
  expect 1 "$UNALLOWED" "$listed"

  # A comment that is never closed hides what follows it, and a warning says so.
  run "$(lines "$REBIND")" "$(lines '## Allowed mutants' '<!--' "$(entry "$REBIND" 'equivalent')")"
  expect 1 "$UNCLOSED" "$UNALLOWED" "$listed"

  # Also when what stands before it passes.
  run "$(lines "$REBIND")" "$(lines '## Allowed mutants' "$(entry "$REBIND" 'equivalent')" '<!--')"
  expect 0 "$UNCLOSED" 'mutants-verdict: passed, 1 surviving mutant(s), all allowed by the PR body'

  # A section heading inside a comment is no heading.
  run "$(lines "$REBIND")" "$(lines '<!--' '## Allowed mutants' '-->' "$(entry "$REBIND" 'equivalent')")"
  expect 1 "$UNALLOWED" "$listed"

  # What stands outside the comments still counts, between two of them and after a heading that
  # one of them holds.
  run "$(lines "$REBIND")" "$(lines '<!-- template -->' '## Allowed mutants' '<!--' '## Old' '-->' \
    "$(entry "$REBIND" 'equivalent <!-- note -->')" '<!-- end -->')"
  expect 0 'mutants-verdict: passed, 1 surviving mutant(s), all allowed by the PR body'
}

an_entry_at_another_line_does_not_allow() {
  local other_line='src/ruleset_definition/validate.rs:1212:35: replace || with && in check_rebinds'
  local other_column='src/ruleset_definition/validate.rs:1211:36: replace || with && in check_rebinds'
  local other
  for other in "$other_line" "$other_column"; do
    run "$(lines "$REBIND")" "$(lines '## Allowed mutants' "$(entry "$other" 'equivalent')")"
    expect 1 "$STALE $other" "$UNALLOWED" "$(entry "$REBIND" '<reason>')"
  done
}

an_entry_matching_no_survivor_is_a_warning() {
  run "$(lines "$REBIND")" \
    "$(lines '## Allowed mutants' "$(entry "$REBIND" 'equivalent')" "$(entry "$HASH" 'equivalent')")"
  expect 0 "$STALE $HASH" \
    'mutants-verdict: passed, 1 surviving mutant(s), all allowed by the PR body'
}

no_surviving_mutant_passes_with_any_body() {
  run '' ''
  expect 0 "$NONE_SURVIVED"

  run '' "$(lines '## Summary' 'No section.')"
  expect 0 "$NONE_SURVIVED"

  # A reason is asked of an entry that allows a survivor; this one allows none.
  run '' "$(lines '## Allowed mutants' "- \`$REBIND\`")"
  expect 0 "$STALE $REBIND" "$NONE_SURVIVED"
}

a_missing_missed_file_is_an_error() {
  printf '' >"$tmp/body.md"
  output=$(bash "$verdict" "$tmp/no-such-missed.txt" "$tmp/body.md" 2>&1)
  status=$?
  expect 2 "error: no such file: $tmp/no-such-missed.txt"

  printf '' >"$tmp/missed.txt"
  output=$(bash "$verdict" "$tmp/missed.txt" "$tmp/no-such-body.md" 2>&1)
  status=$?
  expect 2 "error: no such file: $tmp/no-such-body.md"
}

fixtures=(
  a_surviving_mutant_without_an_entry_fails
  a_surviving_mutant_allowed_with_a_reason_passes
  an_allowed_mutant_without_a_reason_fails
  an_entry_outside_the_section_does_not_allow
  an_entry_inside_an_html_comment_does_not_allow
  an_entry_at_another_line_does_not_allow
  an_entry_matching_no_survivor_is_a_warning
  no_surviving_mutant_passes_with_any_body
  a_missing_missed_file_is_an_error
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
