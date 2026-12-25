#!/usr/bin/env bash
# The verdict of mutation testing of the diff (guardrail #179, ADR-0078): a surviving mutant fails
# unless the PR body allows it with a reason. Text in, exit code out: no network and no cargo.
#   mutants-verdict.sh <missed.txt> <file with the PR body>
# The PR body allows a mutant in its section "## Allowed mutants", which runs to the next "## "
# heading, with one line for each:
#   - `<the line of missed.txt, exactly>` — <reason>
# What an HTML comment holds is not read: the rendered PR does not show it, so it allows nothing
# and is no reason.
# Exit: 0 passed, 1 a survivor is not allowed or has no reason, 2 a missing file or wrong use.
# Its fixtures are mutants-verdict.test.sh.
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: mutants-verdict.sh <missed-file> <pr-body-file>" >&2
  exit 2
fi
for file in "$@"; do
  if [ ! -f "$file" ]; then
    echo "error: no such file: $file" >&2
    exit 2
  fi
done

# `|| [ -n "$line" ]` keeps a last line that has no newline; a GitHub body has CRLF line ends.
survivors=()
while IFS= read -r line || [ -n "$line" ]; do
  line=${line%$'\r'}
  if [ -n "$line" ]; then survivors+=("$line"); fi
done <"$1"

# The body without its HTML comments. A comment that is never closed hides the rest of the body.
body=$(cat "$2")
visible=''
while [[ $body == *'<!--'* ]]; do
  visible+=${body%%'<!--'*}
  body=${body#*'<!--'}
  if [[ $body == *'-->'* ]]; then
    body=${body#*'-->'}
  else
    echo "warning: an HTML comment in the PR body is never closed; the rest of the body is ignored" >&2
    body=''
  fi
done
visible+=$body

entries=()
in_section=0
while IFS= read -r line; do
  line=${line%$'\r'}
  if [[ $line == '## '* ]]; then
    in_section=0
    if [[ $line =~ ^'## Allowed mutants'[[:space:]]*$ ]]; then in_section=1; fi
  elif [ "$in_section" -eq 1 ] && [[ $line == '- `'* ]]; then
    entries+=("$line")
  fi
done <<<"$visible"

# Every comparison below quotes the mutant's name, so it is compared as a fixed string: the names
# hold `||`, `*`, `<` and `[..]`.
used=()
no_reason=()
unallowed=()
for survivor in "${survivors[@]}"; do
  prefix="- \`$survivor\`"
  found=0
  reasoned=0
  for i in "${!entries[@]}"; do
    if [[ ${entries[i]} == "$prefix"* ]]; then
      found=1
      used[i]=1
      rest=${entries[i]#"$prefix"}
      if [[ $rest == ' — '* ]]; then
        reason=${rest#' — '}
        reason=${reason#"${reason%%[![:space:]]*}"}
        reason=${reason%"${reason##*[![:space:]]}"}
        # The placeholder of the line this script prints is not a reason.
        if [ -n "$reason" ] && [ "$reason" != '<reason>' ]; then reasoned=1; fi
      fi
    fi
  done
  if [ "$found" -eq 0 ]; then
    unallowed+=("$survivor")
  elif [ "$reasoned" -eq 0 ]; then
    no_reason+=("$survivor")
  fi
done

for i in "${!entries[@]}"; do
  if [ -z "${used[i]:-}" ]; then
    name=${entries[i]#'- `'}
    if [[ $name == *'` — '* ]]; then name=${name%%'` — '*}; else name=${name%'`'*}; fi
    echo "warning: allowed mutant did not survive: $name" >&2
  fi
done

for survivor in "${no_reason[@]}"; do
  echo "error: allowed mutant without a reason: $survivor" >&2
done

if [ "${#unallowed[@]}" -gt 0 ]; then
  echo 'error: surviving mutants that the PR body does not allow. Add a test that fails on each, or paste its line under "## Allowed mutants" with a reason:' >&2
  for survivor in "${unallowed[@]}"; do
    printf -- '- `%s` — <reason>\n' "$survivor" >&2
  done
fi

if [ $((${#no_reason[@]} + ${#unallowed[@]})) -gt 0 ]; then
  exit 1
fi
if [ "${#survivors[@]}" -eq 0 ]; then
  echo "mutants-verdict: passed, no surviving mutant"
else
  echo "mutants-verdict: passed, ${#survivors[@]} surviving mutant(s), all allowed by the PR body"
fi
