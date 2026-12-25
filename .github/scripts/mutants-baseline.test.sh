#!/usr/bin/env bash
# The fixtures of mutants-baseline.sh (guardrail #179, ADR-0078). Each calls the script on a
# literal text in the shape of cargo-mutants' mutants.out/log/baseline.log and compares its exit
# code and its whole output. The CI job `mutants-verdict` runs this file; by hand:
#   bash .github/scripts/mutants-baseline.test.sh
set -uo pipefail

check="$(cd "$(dirname "$0")" && pwd)/mutants-baseline.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

CARGO='/home/runner/.rustup/toolchains/1.95.0-x86_64-unknown-linux-gnu/bin/cargo'
NO_RUN_FOUND="error: the baseline log shows no successful 'cargo test' run in the form this script reads"
NOT_RUN='error: the baseline log does not show that these crates had their tests run:'

lines() { printf '%s\n' "$@"; }

# The log of a baseline: the build, then the test run with the given --package arguments and result.
log() { # <build packages> <test packages> <test result>
  lines '' '*** baseline' '' \
    "*** $CARGO test --no-run --profile=mutants --verbose $1" \
    '   Compiling tcg-loader v0.1.0 (/work/crates/tcg-loader)' \
    '   Compiling tcg-wire v0.1.0 (/work/crates/tcg-wire)' \
    '' '*** result: Success' '' \
    "*** $CARGO test --profile=mutants --verbose $2" \
    '     Running `/work/target/mutants/deps/tcg_engine-51403289d8d98fdf`' \
    'test result: ok. 4 passed; 0 failed' \
    '' "*** result: $3"
}

ALL='--package=tcg-engine@0.1.0 --package=tcg-engine --package=tcg-loader --package=tcg-wire'
ENGINE='--package=tcg-engine@0.1.0'

# run <log text> <crate>...
run() {
  printf '%s\n' "$1" >"$tmp/baseline.log"
  shift
  output=$(bash "$check" "$tmp/baseline.log" "$@" 2>&1)
  status=$?
}

# expect <exit code> [<output line>...]
expect() {
  local code=$1 wanted=''
  shift
  if [ "$#" -gt 0 ]; then wanted=$(lines "$@"); fi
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

a_baseline_that_ran_every_crate_of_the_group_passes() {
  run "$(log "$ALL" "$ALL" Success)" tcg-engine tcg-loader tcg-wire
  expect 0

  run "$(log '--package=tcg-wasm@0.1.0' '--package=tcg-wasm@0.1.0' Success)" tcg-wasm
  expect 0
}

a_baseline_that_ran_only_the_mutated_crate_fails() {
  run "$(log "$ENGINE" "$ENGINE" Success)" tcg-engine tcg-loader tcg-wire
  expect 1 "$NOT_RUN tcg-loader tcg-wire"
}

a_crate_that_was_only_built_or_compiled_does_not_count() {
  # The build names all three and compiles them; the test run names the engine alone.
  run "$(log "$ALL" "$ENGINE" Success)" tcg-engine tcg-loader tcg-wire
  expect 1 "$NOT_RUN tcg-loader tcg-wire"
}

a_longer_crate_name_does_not_count() {
  run "$(log "$ALL" '--package=tcg-engine --package=tcg-loader-extra --package=tcg-wire' Success)" \
    tcg-engine tcg-loader tcg-wire
  expect 1 "$NOT_RUN tcg-loader"
}

a_test_run_that_did_not_succeed_proves_nothing() {
  local result
  for result in 'Failure(101)' Timeout; do
    run "$(log "$ALL" "$ALL" "$result")" tcg-engine tcg-loader tcg-wire
    expect 1 "$NO_RUN_FOUND"
  done

  # A test run whose result line is missing: the log was cut short.
  run "$(lines "*** $CARGO test --profile=mutants --verbose $ALL")" tcg-engine
  expect 1 "$NO_RUN_FOUND"
}

an_unrecognised_log_fails() {
  local text
  for text in '' 'all 312 tests passed' \
    "$(lines "*** $CARGO test --no-run --verbose $ALL" '*** result: Success')" \
    "$(lines "*** $CARGO nextest run --verbose $ALL" '*** result: Success')"; do
    run "$text" tcg-engine
    expect 1 "$NO_RUN_FOUND"
  done

  # The packages in another form than --package=<name>.
  run "$(log "$ALL" '-p tcg-engine --package tcg-engine' Success)" tcg-engine
  expect 1 "$NOT_RUN tcg-engine"
}

a_missing_log_is_an_error() {
  output=$(bash "$check" "$tmp/no-such.log" tcg-engine 2>&1)
  status=$?
  expect 2 "error: no baseline log at $tmp/no-such.log"
}

a_call_without_a_crate_is_an_error() {
  run "$(log "$ALL" "$ALL" Success)"
  expect 2 'usage: mutants-baseline.sh <baseline.log> <crate>...'
}

fixtures=(
  a_baseline_that_ran_every_crate_of_the_group_passes
  a_baseline_that_ran_only_the_mutated_crate_fails
  a_crate_that_was_only_built_or_compiled_does_not_count
  a_longer_crate_name_does_not_count
  a_test_run_that_did_not_succeed_proves_nothing
  an_unrecognised_log_fails
  a_missing_log_is_an_error
  a_call_without_a_crate_is_an_error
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
