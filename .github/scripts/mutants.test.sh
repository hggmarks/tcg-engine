#!/usr/bin/env bash
# The fixtures of mutants.sh's own rules (guardrail #179, ADR-0078). Each runs the script in a
# throwaway repository with a stub `cargo` first on PATH, so no mutant is built. The CI job
# `mutants-verdict` runs this file; by hand:
#   bash .github/scripts/mutants.test.sh
set -uo pipefail

scripts="$(cd "$(dirname "$0")" && pwd)"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

stub="$tmp/stub"
work="$tmp/work"

# The stub answers `cargo mutants --list` with the file `list` and the code `list_code`; a run
# copies the files of `out/` into mutants.out, as cargo-mutants would write them, and ends with
# `code`. Every call is recorded in `calls`.
mkdir -p "$tmp/bin"
cat >"$tmp/bin/cargo" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$STUB/calls"
for argument in "$@"; do
  if [ "$argument" = --list ]; then
    cat "$STUB/list"
    exit "$(cat "$STUB/list_code")"
  fi
done
mkdir -p mutants.out
cp -r "$STUB/out/." mutants.out/
exit "$(cat "$STUB/code")"
EOF
chmod +x "$tmp/bin/cargo"

git_quietly() {
  git -c user.name=fixture -c user.email=fixture@example.invalid -c commit.gpgsign=false "$@" \
    >/dev/null 2>&1
}

# The repository the fixtures clone: the root package, the four crates and the scripts under test.
origin="$tmp/origin"
sources=(src crates/tcg-loader/src crates/tcg-wire/src crates/tcg-wasm/src crates/tcg-selfplay/src)
mkdir -p "$origin/.github/scripts"
for directory in "${sources[@]}"; do
  mkdir -p "$origin/$directory"
  echo 'pub fn one() {}' >"$origin/$directory/lib.rs"
done
cp "$scripts/mutants.sh" "$scripts/mutants-baseline.sh" "$origin/.github/scripts/"
echo 'mutants.out*/' >"$origin/.gitignore"
(cd "$origin" && git_quietly init -b main && git_quietly add -A && git_quietly commit -m base) ||
  { echo "error: the fixture repository could not be made" >&2; exit 1; }

MUTANT='src/lib.rs:2:1: replace two with ()'

# A clone whose HEAD changes a source of every crate, and a stub that lists one mutant, ends a run
# with 0, and wrote a survivor-free run whose baseline tested the three core crates.
fresh() {
  rm -rf "$work" "$stub"
  git_quietly clone "$origin" "$work"
  local directory
  for directory in "${sources[@]}"; do
    echo 'pub fn two() {}' >>"$work/$directory/lib.rs"
  done
  (cd "$work" && git_quietly commit -am change)
  mkdir -p "$stub/out/log"
  : >"$stub/calls"
  echo "$MUTANT" >"$stub/list"
  echo 0 >"$stub/list_code"
  echo 0 >"$stub/code"
  : >"$stub/out/missed.txt"
  : >"$stub/out/timeout.txt"
  baseline tcg-engine tcg-loader tcg-wire
}

# The stub's baseline log: a successful test run of these crates.
baseline() {
  local packages='' crate
  for crate in "$@"; do packages+=" --package=$crate"; done
  printf '*** /bin/cargo test --verbose%s\n*** result: Success\n' "$packages" \
    >"$stub/out/log/baseline.log"
}

# Writes a file of the clone and commits it.
commit_file() { # <path> <line>...
  local path=$1
  shift
  mkdir -p "$work/$(dirname "$path")"
  printf '%s\n' "$@" >"$work/$path"
  (cd "$work" && git_quietly add -A && git_quietly commit -m file)
}

# Runs mutants.sh in the clone and sets `status` and `output`.
mutants() {
  output=$(cd "$work" && PATH="$tmp/bin:$PATH" STUB="$stub" bash .github/scripts/mutants.sh "$@" 2>&1)
  status=$?
}

fail() {
  echo "  $*"
  printf '%s\n' "$output" | sed 's/^/    /'
  failed=1
}

expect_exit() { [ "$status" = "$1" ] || fail "exit code: expected $1, got $status"; }
expect_says() { [[ $output == *"$1"* ]] || fail "the output lacks: $1"; }

# The list mutants.out/<name> holds exactly this text.
expect_list() { # <name> <text>
  if [ ! -f "$work/mutants.out/$1" ]; then
    fail "mutants.out/$1 is missing"
  elif [ "$(cat "$work/mutants.out/$1")" != "$2" ]; then
    fail "mutants.out/$1: expected '$2', got '$(cat "$work/mutants.out/$1")'"
  fi
}

expect_no_lists() {
  local name
  for name in missed.txt timeout.txt; do
    [ ! -e "$work/mutants.out/$name" ] || fail "mutants.out/$name was left after a failure"
  done
}

# The calls of the stub that ran mutants, and all of them.
runs() { grep -cv -- ' --list ' "$stub/calls"; }
calls() { wc -l <"$stub/calls" | tr -d ' '; }

a_group_without_a_changed_source_calls_no_cargo() {
  fresh
  (cd "$work" && git_quietly reset --hard HEAD~1)
  mutants core
  expect_exit 0
  expect_says 'no changed source'
  expect_list missed.txt ''
  expect_list timeout.txt ''
  [ "$(calls)" = 0 ] || fail "cargo was called"
}

a_listing_without_a_mutant_runs_nothing_and_leaves_empty_lists() {
  fresh
  : >"$stub/list"
  mutants core
  expect_exit 0
  expect_says 'no mutant in the diff for this run'
  expect_list missed.txt ''
  expect_list timeout.txt ''
  [ "$(runs)" = 0 ] || fail "mutants were run"
}

a_listing_that_fails_is_not_no_mutant() {
  fresh
  : >"$stub/list"
  echo 6 >"$stub/list_code"
  mutants core
  expect_exit 6
  expect_no_lists
}

each_accepted_exit_code_leaves_the_lists_of_the_run() {
  local code
  for code in 0 2 3; do
    fresh
    echo "$code" >"$stub/code"
    echo "$MUTANT" >"$stub/out/missed.txt"
    echo 'src/lib.rs:2:1: replace two with loop {}' >"$stub/out/timeout.txt"
    mutants core
    expect_exit 0
    expect_list missed.txt "$MUTANT"
    expect_list timeout.txt 'src/lib.rs:2:1: replace two with loop {}'
    expect_says '1 surviving mutant(s)'
    expect_says 'and 1 timed out'
  done
}

a_rejected_exit_code_fails_with_it_and_leaves_no_list() {
  local code
  for code in 1 4 6; do
    fresh
    echo "$code" >"$stub/code"
    mutants core
    expect_exit "$code"
    expect_says "cargo mutants exited $code"
    expect_no_lists
  done
}

a_run_that_wrote_no_list_is_an_error() {
  local name
  for name in missed.txt timeout.txt; do
    fresh
    rm "$stub/out/$name"
    mutants core
    expect_exit 1
    expect_says "wrote no mutants.out/$name"
    expect_no_lists
  done
}

a_baseline_that_did_not_run_every_crate_fails_and_leaves_no_list() {
  fresh
  baseline tcg-engine
  mutants core
  expect_exit 1
  expect_says 'did not run the tests of all its crates'
  expect_no_lists
}

nothing_of_an_earlier_run_stands_for_this_one() {
  # An earlier run left a good baseline log and lists; this one writes no log.
  fresh
  mutants core
  expect_exit 0
  rm "$stub/out/log/baseline.log"
  mutants core
  expect_exit 1
  expect_no_lists

  # And this one fails at the listing.
  fresh
  mutants core
  echo 6 >"$stub/list_code"
  mutants core
  expect_exit 6
  expect_no_lists

  # Nor is anything left by a run that stops before cargo.
  fresh
  mutants core
  echo 'pub fn three() {}' >>"$work/src/lib.rs"
  mutants core
  expect_exit 2
  expect_no_lists
}

a_dirty_source_tree_fails() {
  fresh
  echo 'pub fn three() {}' >>"$work/src/lib.rs"
  mutants core
  expect_exit 2
  expect_says 'differ from HEAD'

  fresh
  echo 'pub fn three() {}' >"$work/crates/tcg-loader/src/untracked.rs"
  mutants core
  expect_exit 2
  expect_says 'differ from HEAD'
  [ "$(calls)" = 0 ] || fail "cargo was called"
}

a_crate_in_no_group_fails() {
  fresh
  mkdir -p "$work/crates/tcg-other"
  mutants core
  expect_exit 2
  expect_says 'crates/tcg-other/ is in no group'
}

an_unknown_group_is_an_error() {
  fresh
  mutants everything
  expect_exit 2
  expect_says 'usage: mutants.sh'
}

each_group_mutates_and_tests_its_own_crates() {
  local arguments package
  fresh
  mutants core
  arguments=$(grep -v -- ' --list ' "$stub/calls")
  for package in tcg-engine tcg-loader tcg-wire; do
    [[ " $arguments " == *" --package $package --cargo-arg=--package=$package "* ]] ||
      fail "core lacks $package: $arguments"
  done
  [[ " $arguments " == *' --profile mutants '* ]] || fail "core lacks its profile: $arguments"
  [[ $arguments != *tcg-wasm* && $arguments != *tcg-selfplay* ]] || fail "core has more: $arguments"

  for package in tcg-wasm tcg-selfplay; do
    fresh
    baseline "$package"
    mutants "${package#tcg-}"
    expect_exit 0
    arguments=$(grep -v -- ' --list ' "$stub/calls")
    [[ " $arguments " == *" --package $package --cargo-arg=--package=$package "* ]] ||
      fail "the group lacks $package: $arguments"
    [[ $arguments != *--profile* && $arguments != *tcg-engine* ]] ||
      fail "the group has more: $arguments"
  done
}

a_copy_of_the_tree_keeps_git_and_in_place_takes_none() {
  fresh
  mutants core
  [[ $(grep -v -- ' --list ' "$stub/calls") == *--copy-vcs=true* ]] || fail "no --copy-vcs=true"

  fresh
  mutants core --in-place
  [[ $(cat "$stub/calls") != *--copy-vcs* ]] || fail "--copy-vcs with --in-place"

  # The extra arguments reach the listing and the run.
  fresh
  mutants core --in-place --shard 1/4
  [ "$(grep -c -- ' --in-place --shard 1/4' "$stub/calls")" = 2 ] ||
    fail "a call lacks the extra arguments: $(cat "$stub/calls")"
}

# .cargo/mutants.toml can exclude mutants (`exclude_re`) and lengthen the timeout.
every_cargo_mutants_call_ignores_the_config_file() {
  fresh
  commit_file .cargo/mutants.toml 'exclude_re = ["two"]'
  mutants core
  expect_exit 0
  [ "$(calls)" = 2 ] || fail "expected the listing and the run"
  [ "$(grep -c -- ' --no-config ' "$stub/calls")" = 2 ] || fail "a call reads the config file"
}

a_source_that_skips_a_mutant_fails_naming_its_line() {
  local line
  for line in '#[mutants::skip]' '#[cfg_attr(miri, mutants::skip)]' '#[cfg_attr(miri, mutants :: skip)]' \
    'use mutants::skip;' 'use ::mutants::*;' 'use {mutants as m};' 'use mutants as m;' \
    'extern crate mutants;'; do
    fresh
    commit_file src/player.rs 'pub fn three() {}' "$line"
    mutants core
    expect_exit 2
    expect_says "src/player.rs:2:$line"
    [ "$(calls)" = 0 ] || fail "cargo was called"
  done

  # In a source the PR does not touch, and in the other crates of each group.
  for line in 'core crates/tcg-loader/src' 'core crates/tcg-wire/src' 'wasm crates/tcg-wasm/src' \
    'selfplay crates/tcg-selfplay/src'; do
    fresh
    commit_file "${line#* }/deep/er.rs" '#[mutants::skip]'
    (cd "$work" && git_quietly push origin HEAD:main)
    mutants "${line%% *}"
    expect_exit 2
    expect_says "${line#* }/deep/er.rs:1:#[mutants::skip]"
    (cd "$origin" && git_quietly reset --hard HEAD~1)
  done

  # A comment that only speaks of mutants is no skip.
  fresh
  commit_file src/player.rs '// Kills the mutants of `two`; use the mutants job to see them.'
  mutants core
  expect_exit 0

  # A search that fails is not a search that found nothing.
  fresh
  printf '#!/usr/bin/env bash\nif [ "$1" = grep ]; then exit 128; fi\nexec "%s" "$@"\n' \
    "$(command -v git)" >"$tmp/bin/git"
  chmod +x "$tmp/bin/git"
  mutants core
  rm "$tmp/bin/git"
  expect_exit 1
  expect_no_lists
  [ "$(calls)" = 0 ] || fail "cargo was called"
}

changed_lists_the_changed_sources_of_the_group() {
  fresh
  mutants wasm --changed
  expect_exit 0
  [ "$output" = 'crates/tcg-wasm/src/lib.rs' ] || fail "expected the wasm source alone"
  [ "$(calls)" = 0 ] || fail "cargo was called"

  # Against the merge base: neither the tip of origin/main, which has moved on, nor the last commit.
  fresh
  (cd "$work" && git_quietly reset --hard HEAD~1)
  commit_file crates/tcg-wasm/src/first.rs 'pub fn first() {}'
  commit_file src/second.rs 'pub fn second() {}'
  echo 'pub fn moved() {}' >>"$origin/crates/tcg-wasm/src/lib.rs"
  (cd "$origin" && git_quietly commit -am moved)
  (cd "$work" && git_quietly fetch origin)
  (cd "$origin" && git_quietly reset --hard HEAD~1)
  mutants wasm --changed
  expect_exit 0
  [ "$output" = 'crates/tcg-wasm/src/first.rs' ] || fail "expected the branch's wasm source alone"
}

fixtures=(
  a_group_without_a_changed_source_calls_no_cargo
  a_listing_without_a_mutant_runs_nothing_and_leaves_empty_lists
  a_listing_that_fails_is_not_no_mutant
  each_accepted_exit_code_leaves_the_lists_of_the_run
  a_rejected_exit_code_fails_with_it_and_leaves_no_list
  a_run_that_wrote_no_list_is_an_error
  a_baseline_that_did_not_run_every_crate_fails_and_leaves_no_list
  nothing_of_an_earlier_run_stands_for_this_one
  a_dirty_source_tree_fails
  a_crate_in_no_group_fails
  an_unknown_group_is_an_error
  each_group_mutates_and_tests_its_own_crates
  a_copy_of_the_tree_keeps_git_and_in_place_takes_none
  every_cargo_mutants_call_ignores_the_config_file
  a_source_that_skips_a_mutant_fails_naming_its_line
  changed_lists_the_changed_sources_of_the_group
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
