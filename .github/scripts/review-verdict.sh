#!/usr/bin/env bash
# The review verdict of a PR (guardrail #175, ADR-0079): the commit status of a head, decided by
# the comments on the PR. Text in, one line out: no network.
#   review-verdict.sh <head-sha> <comments-file>
# The comments file has one trusted comment per line, oldest first, each body base64-encoded; an
# empty file means no comment. The output is one line, `<state> <description>`, where the state is
# success, pending or failure.
#
# The verdict comment is the last one that begins a marker, and its last such marker is the verdict:
# `<!-- review-verdict: <verdict> @ <40-hex head sha> -->`, where <verdict> is READY TO MERGE, READY
# AFTER CLEANUPS or CHANGES NEEDED. A marker is found loosely, by `<!--` and the words "review
# verdict" however they are spaced, joined or cased, and read strictly: one that is not exactly so
# keeps the status pending rather than being skipped, which would leave an older one standing. A
# comment without any marker is ignored. A verdict comment with a cleanup heading is not yet ready:
# a line of 1 to 6 `#`, indented by at most 3 spaces, whose text starts with "non-blocking" or
# "cleanup", in any case, with or without the hyphen and after any punctuation such as bold.
# Exit: 0 for every state; 2 on wrong use, a missing file, a head that is not 40 lowercase hex or a
# line that is not base64, and then no state is printed.
# Its fixtures are review-verdict.test.sh.
set -euo pipefail

if [ "$#" -ne 2 ]; then
  echo "usage: review-verdict.sh <head-sha> <comments-file>" >&2
  exit 2
fi
head=$1
file=$2
if [[ ! $head =~ ^[0-9a-f]{40}$ ]]; then
  echo "error: not a head sha: $head" >&2
  exit 2
fi
if [ ! -f "$file" ]; then
  echo "error: no such file: $file" >&2
  exit 2
fi

# The loose start of a marker, matched against lowercased text. The `.*` before it is greedy, so
# the match is of the last one.
opening='^(.*)<!--[[:space:]]*review[-_[:space:]]*verdict'
comment=''
number=0
# `|| [ -n "$line" ]` keeps a last line that has no newline.
while IFS= read -r line || [ -n "$line" ]; do
  number=$((number + 1))
  if ! body=$(printf '%s' "$line" | base64 -d 2>/dev/null); then
    echo "error: line $number of $file is not base64" >&2
    exit 2
  fi
  if [[ ${body,,} =~ $opening ]]; then
    comment=$body
    before=${#BASH_REMATCH[1]}
  fi
done <"$file"

if [ -z "$comment" ]; then
  echo "pending No review verdict on this PR yet"
  exit 0
fi

# The last marker of the comment and what follows it. The pattern needs no `^`: a later exact marker
# would be a later opening.
last=${comment:before}
pattern='<!-- review-verdict: (READY TO MERGE|READY AFTER CLEANUPS|CHANGES NEEDED) @ ([0-9a-f]{40}) -->'
if [[ ! $last =~ $pattern ]]; then
  echo "pending The last review verdict is not readable"
  exit 0
fi
verdict=${BASH_REMATCH[1]}
sha=${BASH_REMATCH[2]}

if [ "$sha" != "$head" ]; then
  echo "pending The last verdict covers ${sha:0:7}, not the head ${head:0:7}"
  exit 0
fi

# Whether a line of the comment is a cleanup heading. A CR at the end of a line changes nothing:
# only the start of the line is read.
lists_cleanups() {
  local line heading='^ {0,3}#{1,6}[[:space:]][^[:alnum:]]*(non[- ]?blocking|clean[- ]?up)'
  while IFS= read -r line; do
    if [[ ${line,,} =~ $heading ]]; then return 0; fi
  done <<<"$comment"
  return 1
}

case $verdict in
  'CHANGES NEEDED') echo "failure CHANGES NEEDED at ${head:0:7}" ;;
  'READY AFTER CLEANUPS') echo "pending READY AFTER CLEANUPS at ${head:0:7}: cleanups are still to be pushed" ;;
  'READY TO MERGE')
    if lists_cleanups; then
      echo "pending READY TO MERGE at ${head:0:7}, but the comment lists cleanups"
    else
      echo "success READY TO MERGE at ${head:0:7}"
    fi
    ;;
esac
