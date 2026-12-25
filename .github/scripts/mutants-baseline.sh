#!/usr/bin/env bash
# Whether a baseline of mutation testing ran the tests of each crate it had to (guardrail #179,
# ADR-0078). cargo-mutants 27.1.0 by itself tests only the mutated packages in its baseline, and
# mutants.sh names the others with --cargo-arg; without them every survivor passes as a timeout.
# Text in, exit code out:
#   mutants-baseline.sh <mutants.out/log/baseline.log> <crate>...
# The proof is the command line of a `cargo test` run that ran its tests (not --no-run) and
# ended in success, with `--package=<crate>` for each crate. A `Compiling` line proves nothing.
# Exit: 0 proven, 1 not proven (an unread format included), 2 a missing log or wrong use.
# Its fixtures are mutants-baseline.test.sh.
set -euo pipefail

if [ "$#" -lt 2 ]; then
  echo "usage: mutants-baseline.sh <baseline.log> <crate>..." >&2
  exit 2
fi
log=$1
shift
if [ ! -f "$log" ]; then
  echo "error: no baseline log at $log" >&2
  exit 2
fi

pending=''
succeeded=''
while IFS= read -r line || [ -n "$line" ]; do
  case $line in
    '*** result: '*)
      if [ "$line" = '*** result: Success' ] && [ -n "$pending" ]; then succeeded=$pending; fi
      pending=''
      ;;
    '*** '*'cargo test '*)
      pending=$line
      if [[ " $line " == *' --no-run '* ]]; then pending=''; fi
      ;;
  esac
done <"$log"

if [ -z "$succeeded" ]; then
  echo "error: the baseline log shows no successful 'cargo test' run in the form this script reads" >&2
  exit 1
fi

# `read -a` splits without expanding the words as file names.
read -ra words <<<"$succeeded"
missing=()
for crate in "$@"; do
  named=0
  for word in "${words[@]}"; do
    # cargo-mutants writes the mutated packages as <name>@<version>.
    if [ "${word%@*}" = "--package=$crate" ]; then named=1; fi
  done
  if [ "$named" -eq 0 ]; then missing+=("$crate"); fi
done

if [ "${#missing[@]}" -gt 0 ]; then
  echo "error: the baseline log does not show that these crates had their tests run: ${missing[*]}" >&2
  exit 1
fi
