#!/usr/bin/env bash
# The test-time budget (guardrail #138, ADR-0058, ADR-0080): runs the `selfplay` test binary of
# tcg-selfplay, which the job built before (`--no-run`), and fails when its normalised time is over
# the budget committed in crates/tcg-selfplay/tests/selfplay-time-budget.txt. The normalised time is
# the measured one scaled by how fast this runner is: the job times the Reference Workload (built
# before, one copy per core) just before and just after, and the file holds the reference time the
# budget was chosen with beside the budget.
#
#   selfplay-time-budget.sh                                          measure, then judge
#   selfplay-time-budget.sh judge <budget-file> <measured-ms> <reference-ms>
#
# A run over the budget is not run again: make the tests cheaper, or raise the budget with the reason
# in an ADR. The fixtures of `judge` are selfplay-time-budget.test.sh.
set -euo pipefail

budget_file="crates/tcg-selfplay/tests/selfplay-time-budget.txt"
reference_workload="target/debug/examples/reference_workload"
# The test threads of the binary, more than a runner's cores: a test thread blocks on a Seed Range
# that another thread is computing, and with a thread per core the core it sat on would be idle. A
# fixed number also keeps how the binary is run the same on a runner with another core count.
selfplay_test_threads=16

# judge <budget-file> <measured-ms> <reference-ms>: prints the times against the budget. Exit code 1
# when the normalised time is over the budget, 2 when an input is no number it can judge.
judge() {
  local file=$1 measured=$2 reference=$3 number='^[1-9][0-9]*$'
  local lines budget committed gated
  # The lines of the file that are not comments: the budget in seconds, then the reference in ms.
  mapfile -t lines < <(grep -vE '^[[:space:]]*(#|$)' "$file" | tr -d ' \t\r')
  budget=${lines[0]-}
  committed=${lines[1]-}
  if ! [[ "$budget" =~ $number && "$committed" =~ $number ]]; then
    echo "error: $file does not hold a budget in seconds and a reference time in milliseconds" >&2
    return 2
  fi
  if ! [[ "$reference" =~ $number ]]; then
    echo "error: the reference time must be a positive number of milliseconds (found: '$reference')" >&2
    return 2
  fi
  if ! [[ "$measured" =~ $number ]]; then
    echo "error: the measured time must be a positive number of milliseconds (found: '$measured')" >&2
    return 2
  fi
  # Rounded up, and compared without a division: nothing is rounded in favour of the run.
  gated=$(((measured * committed + reference - 1) / reference))
  echo "selfplay binary: measured ${measured} ms, reference ${reference} ms (committed ${committed} ms), gated ${gated} ms, budget ${budget} s"
  if ((measured * committed > budget * 1000 * reference)); then
    echo "error: the selfplay test binary is over its budget. Make the tests cheaper, or raise the budget with the reason in an ADR." >&2
    return 1
  fi
}

# The wall time of a command in milliseconds, rounded down, left in `elapsed_ms`.
timed() {
  local start end
  start=$(date +%s%N)
  "$@"
  end=$(date +%s%N)
  elapsed_ms=$(((end - start) / 1000000))
}

# One copy of the Reference Workload per core, all at once.
reference() {
  local pids=() pid
  for _ in $(seq "$(nproc)"); do
    "$reference_workload" >/dev/null &
    pids+=("$!")
  done
  for pid in "${pids[@]}"; do
    wait "$pid"
  done
}

if [ "${1-}" = judge ]; then
  if [ "$#" != 4 ]; then
    echo "usage: selfplay-time-budget.sh judge <budget-file> <measured-ms> <reference-ms>" >&2
    exit 2
  fi
  judge "$2" "$3" "$4"
  exit
fi

timed reference
before=$elapsed_ms
timed cargo test -p tcg-selfplay --test selfplay -- --test-threads="$selfplay_test_threads"
measured=$((elapsed_ms + 1))
timed reference
after=$elapsed_ms
echo "reference workload: ${before} ms before, ${after} ms after"
judge "$budget_file" "$measured" "$(((before + after) / 2))"
