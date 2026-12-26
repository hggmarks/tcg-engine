#!/usr/bin/env bash
# The fixtures of selfplay-time-budget.sh (guardrail #138, ticket #188, ADR-0080). Each calls the
# script's `judge` on a budget file written here and on given times, and compares its exit code and
# its whole output as fixed strings. The CI job `selfplay-time-budget` runs this file before it
# trusts the script; by hand:
#   bash .github/scripts/selfplay-time-budget.test.sh
set -uo pipefail

script="$(cd "$(dirname "$0")" && pwd)/selfplay-time-budget.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# `judge` reads only what it is given: run it where the repository is not.
cd "$tmp" || exit 1

OVER='error: the selfplay test binary is over its budget. Make the tests cheaper, or raise the budget with the reason in an ADR.'
MALFORMED="error: $tmp/budget does not hold a budget in seconds and a reference time in milliseconds"

# Writes the budget file: a comment, a blank line, then the given lines.
budget() { printf '%s\n' '# a comment' '' "$@" >"$tmp/budget"; }

# judge <measured ms> <reference ms>: sets `status` and `output` (stdout and stderr).
judge() {
  output=$(bash "$script" judge "$tmp/budget" "$1" "$2" 2>&1)
  status=$?
}

# expect <exit code> <output line>...
expect() {
  local code=$1 wanted
  shift
  wanted=$(printf '%s\n' "$@")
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

# A runner twice as slow as the committed reference: 200 s count as 100 s.
a_time_under_the_budget_passes() {
  budget 120 5000
  judge 200000 10000
  expect 0 'selfplay binary: measured 200000 ms, reference 10000 ms (committed 5000 ms), gated 100000 ms, budget 120 s'
}

a_time_equal_to_the_budget_passes() {
  budget 120 5000
  judge 120000 5000
  expect 0 'selfplay binary: measured 120000 ms, reference 5000 ms (committed 5000 ms), gated 120000 ms, budget 120 s'
}

# A runner twice as fast as the committed reference: 61 s count as 122 s.
a_time_over_the_budget_fails() {
  budget 120 5000
  judge 61000 2500
  expect 1 'selfplay binary: measured 61000 ms, reference 2500 ms (committed 5000 ms), gated 122000 ms, budget 120 s' "$OVER"
}

a_time_one_millisecond_over_the_budget_fails() {
  budget 120 5000
  judge 120001 5000
  expect 1 'selfplay binary: measured 120001 ms, reference 5000 ms (committed 5000 ms), gated 120001 ms, budget 120 s' "$OVER"
}

# 240001 ms on a runner twice as slow is half a millisecond over: it is not rounded down.
a_fraction_of_a_millisecond_over_the_budget_fails() {
  budget 120 5000
  judge 240001 10000
  expect 1 'selfplay binary: measured 240001 ms, reference 10000 ms (committed 5000 ms), gated 120001 ms, budget 120 s' "$OVER"
}

a_budget_that_is_no_number_is_an_error() {
  budget '120 s' 5000
  judge 100000 5000
  expect 2 "$MALFORMED"
}

a_budget_file_without_a_reference_time_is_an_error() {
  budget 120
  judge 100000 5000
  expect 2 "$MALFORMED"
}

a_zero_reference_time_is_an_error() {
  budget 120 5000
  judge 100000 0
  expect 2 "error: the reference time must be a positive number of milliseconds (found: '0')"
}

cases=(
  a_time_under_the_budget_passes
  a_time_equal_to_the_budget_passes
  a_time_over_the_budget_fails
  a_time_one_millisecond_over_the_budget_fails
  a_fraction_of_a_millisecond_over_the_budget_fails
  a_budget_that_is_no_number_is_an_error
  a_budget_file_without_a_reference_time_is_an_error
  a_zero_reference_time_is_an_error
)

failures=0
for case in "${cases[@]}"; do
  failed=0
  "$case"
  if [ "$failed" = 0 ]; then
    echo "ok   $case"
  else
    echo "FAIL $case"
    failures=$((failures + 1))
  fi
done

if [ "$failures" -gt 0 ]; then
  echo "$failures of ${#cases[@]} cases failed"
  exit 1
fi
echo "all ${#cases[@]} cases passed"
