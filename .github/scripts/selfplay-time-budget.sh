#!/usr/bin/env bash
# The test-time budget (guardrail #138, ADR-0058): runs the `selfplay` test binary of tcg-selfplay,
# which the job built before (`--no-run`), times only that run, and fails when it takes longer than
# the budget committed in crates/tcg-selfplay/tests/selfplay-time-budget.txt. Raising the budget
# means changing that file, with the reason in an ADR.
set -euo pipefail

budget_file="crates/tcg-selfplay/tests/selfplay-time-budget.txt"
budget=$(grep -vE '^[[:space:]]*(#|$)' "$budget_file" | head -n 1 | tr -d '[:space:]')
if ! [[ "$budget" =~ ^[0-9]+$ ]]; then
  echo "error: $budget_file holds no integer number of seconds (found: '$budget')" >&2
  exit 2
fi

start=$(date +%s)
cargo test -p tcg-selfplay --test selfplay
end=$(date +%s)
measured=$((end - start))

echo "selfplay binary: measured ${measured} s, budget ${budget} s"
if [ "$measured" -gt "$budget" ]; then
  echo "error: the selfplay test binary took ${measured} s, over its budget of ${budget} s ($budget_file). Make the tests cheaper, or raise the budget with the reason in an ADR." >&2
  exit 1
fi
