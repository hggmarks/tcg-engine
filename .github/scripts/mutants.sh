#!/usr/bin/env bash
# Mutation testing of the diff (guardrail #179, ADR-0078), for one group of crates: runs
# `cargo mutants` on the mutants of the sources that HEAD changes since its merge base with
# origin/main. Used by .github/workflows/mutants.yml and by hand:
#   .github/scripts/mutants.sh <core|wasm|selfplay> [extra cargo-mutants args]
#   .github/scripts/mutants.sh <core|wasm|selfplay> --changed    # only list the changed sources
# By hand it mutates a copy of the tree; CI passes --in-place.
#
# Where mutants were tested, the baseline log must show that the tests of every crate of the group
# ran (mutants-baseline.sh). Only the PR body exempts a mutant: cargo-mutants reads no config file
# here, and a source that names its `mutants::skip` attribute fails.
#
# A run that ends with exit 0 leaves mutants.out/missed.txt, one surviving mutant on each line, and
# mutants.out/timeout.txt, one on each line that ran into the timeout and so counts as caught;
# each is empty when there is none. Surviving mutants do not fail this script (mutants-verdict.sh
# decides); anything that kept the mutants from being tested does, a red baseline included, and
# then there is neither file.
# Its fixtures are mutants.test.sh.
set -euo pipefail

group=${1:-}
case $group in
  core)
    # The tests of the three crates run for a mutant of any of them; not those of selfplay and
    # wasm (ADR-0078).
    packages=(tcg-engine tcg-loader tcg-wire)
    sources=(':(glob)src/**/*.rs' ':(glob)crates/tcg-loader/src/**/*.rs' ':(glob)crates/tcg-wire/src/**/*.rs')
    profile=(--profile mutants)
    ;;
  wasm)
    packages=(tcg-wasm)
    sources=(':(glob)crates/tcg-wasm/src/**/*.rs')
    profile=()
    ;;
  selfplay)
    packages=(tcg-selfplay)
    sources=(':(glob)crates/tcg-selfplay/src/**/*.rs')
    profile=()
    ;;
  *)
    echo "usage: mutants.sh <core|wasm|selfplay> [extra cargo-mutants args]" >&2
    exit 2
    ;;
esac
shift

cd "$(git rev-parse --show-toplevel)"

# Nothing of an earlier run may stand for this one, whatever stops this one.
discard() { rm -f mutants.out/missed.txt mutants.out/timeout.txt; }
if [ "${1:-}" != --changed ]; then
  discard
  rm -f mutants.out/log/baseline.log
fi

# A crate that no group names would never be mutated.
for crate in crates/*/; do
  case $crate in
    crates/tcg-loader/ | crates/tcg-wire/ | crates/tcg-wasm/ | crates/tcg-selfplay/) ;;
    *)
      echo "error: $crate is in no group of .github/scripts/mutants.sh" >&2
      exit 2
      ;;
  esac
done

base=$(git merge-base HEAD origin/main)

if [ "${1:-}" = --changed ]; then
  git diff --name-only "$base" HEAD -- "${sources[@]}"
  exit 0
fi

# --in-diff reads line numbers: a tree that differs from HEAD would silently match no mutant.
if [ -n "$(git status --porcelain --untracked-files=all -- "${sources[@]}")" ]; then
  echo "error: the sources of group $group differ from HEAD; commit them first" >&2
  exit 2
fi

# cargo-mutants leaves out what `#[mutants::skip]` or `cfg_attr(.., mutants::skip)` marks, and the
# run then looks like one with no mutant there. The match is loose: any `mutants::skip`, or an
# import of `mutants`, in any source of the group.
skip='mutants[[:space:]]*::[[:space:]]*skip|(use|extern[[:space:]]+crate)[[:space:]{:]+mutants([^[:alnum:]_]|$)'
# git grep exits 1 when nothing matches.
skips=$(git grep -nE "$skip" -- "${sources[@]}") || [ "$?" -eq 1 ]
if [ -n "$skips" ]; then
  echo "error: a source of group $group names mutants::skip, which would exempt code from mutation testing without an entry in the PR body (ADR-0078):" >&2
  echo "$skips" >&2
  exit 2
fi

no_survivor() {
  mkdir -p mutants.out
  : >mutants.out/missed.txt
  : >mutants.out/timeout.txt
}

diff_file=$(mktemp)
trap 'rm -f "$diff_file"' EXIT
git diff --no-color --no-ext-diff --src-prefix=a/ --dst-prefix=b/ "$base" HEAD -- "${sources[@]}" >"$diff_file"
if [ ! -s "$diff_file" ]; then
  echo "group $group: no changed source since $base, so no mutant"
  no_survivor
  exit 0
fi

# --no-config: .cargo/mutants.toml can exclude mutants and lengthen the timeout.
args=(--no-config --in-diff "$diff_file" --output . "${profile[@]}")
# --package says what is mutated, --cargo-arg what every build and test run names, the baseline's
# included. cargo-mutants 27.1.0 runs the baseline on the packages that hold mutants only, whatever
# --test-package or --test-workspace say: a red test of another crate would then "catch" every
# mutant, and the timeout, taken from that shorter run, would count every survivor as caught.
for package in "${packages[@]}"; do
  args+=(--package "$package" --cargo-arg="--package=$package")
done
# Tests read .git (tests/adr_back_links.rs), so a copy of the tree needs it.
in_place=0
for argument in "$@"; do
  if [ "$argument" = --in-place ]; then in_place=1; fi
done
if [ "$in_place" -eq 0 ]; then args+=(--copy-vcs=true); fi

# No mutant (a diff with none, or a shard with none) is what the listing says, before anything runs:
# afterwards, a run without a baseline log would look the same as one that tested nothing.
listed=$(cargo mutants --list "${args[@]}" "$@")
if [ -z "$listed" ]; then
  echo "group $group: no mutant in the diff for this run"
  no_survivor
  exit 0
fi

# Never --baseline skip: a test that is already red would "catch" every mutant.
code=0
cargo mutants "${args[@]}" "$@" || code=$?

# 0: every mutant caught, or none; 2: some survived; 3: some timed out.
case $code in
  0 | 2 | 3) ;;
  *)
    discard
    echo "error: cargo mutants exited $code, so the mutants of group $group were not tested (4: the tests fail without any mutant)" >&2
    exit "$code"
    ;;
esac
# Exit 0 of cargo-mutants says nothing of what the baseline ran.
if ! bash .github/scripts/mutants-baseline.sh mutants.out/log/baseline.log "${packages[@]}"; then
  discard
  echo "error: the baseline of group $group did not run the tests of all its crates, so its result cannot be trusted (ADR-0078)" >&2
  exit 1
fi
for list in missed.txt timeout.txt; do
  if [ ! -f "mutants.out/$list" ]; then
    discard
    echo "error: cargo mutants exited $code and wrote no mutants.out/$list" >&2
    exit 1
  fi
done
echo "group $group: $(wc -l <mutants.out/missed.txt) surviving mutant(s), listed in mutants.out/missed.txt, and $(wc -l <mutants.out/timeout.txt) timed out"
