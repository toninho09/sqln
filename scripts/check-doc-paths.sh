#!/bin/sh
# Fail if a document names a repository path that does not exist, so the feature
# map, the agent rules, and the guides never send an agent to a moved or deleted
# file. By default it reads AGENTS.md, the documents of docs/, the sections
# of docs/architecture/, docs/ui/, and docs/plan/, and the agent skills of
# .agents/skills/ with their references. The decision records keep the
# paths of their date, so it leaves docs/decisions/ out.
#
# The check reads the text between backticks that starts with src/, crates/,
# tests/, benches/, scripts/, docs/, or .agents/. A path with * must match at least one
# file. A path with a placeholder, such as crates/<driver>/src/, is skipped.
#
# It also checks that each row of '## Map' of docs/FEATURE-MAP.md names a section
# "## <number>. <feature>" with the same number and name, and that each such
# section has a row, so a command that prints a section by its map name works.
# Usage: scripts/check-doc-paths.sh [documents]

[ "$#" -gt 0 ] || set -- AGENTS.md docs/*.md docs/architecture/*.md docs/ui/*.md docs/plan/*.md \
  .agents/skills/*/SKILL.md .agents/skills/*/references/*.md

status=0
for doc in "$@"; do
  # Each line of the list has the line number, a tab, and the path.
  awk '{
    line = $0
    while (match(line, /`(src|crates|tests|benches|scripts|docs|\.agents)\/[^` ]*`/)) {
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

# The rows of the map and the section headings must be the same list.
map=docs/FEATURE-MAP.md
if [ -f "$map" ]; then
  rows=$(awk '/^## Map$/ { inside = 1; next } /^## / { inside = 0 } inside' "$map" |
    sed -n 's/^| \([0-9][0-9]*\) | \(.*\) |$/\1. \2/p')
  heads=$(sed -n 's/^## \([0-9][0-9]*\. .*\)$/\1/p' "$map")
  if [ "$rows" != "$heads" ]; then
    echo "check-doc-paths: the rows of '## Map' of $map differ from its section headings:" >&2
    printf '%s\n' "$rows" >"${TMPDIR:-/tmp}/check-doc-paths-rows.$$"
    printf '%s\n' "$heads" | diff "${TMPDIR:-/tmp}/check-doc-paths-rows.$$" - >&2
    rm -f "${TMPDIR:-/tmp}/check-doc-paths-rows.$$"
    status=1
  fi
fi

exit "$status"
