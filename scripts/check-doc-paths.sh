#!/bin/sh
# Fail if a document names a repository path that does not exist, so the feature
# map, the agent rules, and the guides never send an agent to a moved or deleted
# file. By default it reads AGENTS.md, the documents of docs/, and the sections
# of docs/architecture/, docs/ui/, and docs/plan/. The decision records keep the
# paths of their date, so it leaves docs/decisions/ out.
#
# The check reads the text between backticks that starts with src/, crates/,
# tests/, benches/, scripts/, or docs/. A path with * must match at least one
# file. A path with a placeholder, such as crates/<driver>/src/, is skipped.
# Usage: scripts/check-doc-paths.sh [documents]

[ "$#" -gt 0 ] || set -- AGENTS.md docs/*.md docs/architecture/*.md docs/ui/*.md docs/plan/*.md

status=0
for doc in "$@"; do
  # Each line of the list has the line number, a tab, and the path.
  awk '{
    line = $0
    while (match(line, /`(src|crates|tests|benches|scripts|docs)\/[^` ]*`/)) {
      path = substr(line, RSTART + 1, RLENGTH - 2)
      line = substr(line, RSTART + RLENGTH)
      if (path !~ /[<>{}]/) print NR "\t" path
    }
  }' "$doc" | while IFS="$(printf '\t')" read -r number path; do
    # The unquoted expansion resolves a glob; without a match it stays as is.
    # shellcheck disable=SC2086
    set -- $path
    if [ ! -e "$1" ]; then
      echo "check-doc-paths: $doc:$number: $path does not exist" >&2
      echo fail
    fi
  done
done | grep -q fail && status=1

exit "$status"
