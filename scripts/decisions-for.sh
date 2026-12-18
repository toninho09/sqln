#!/bin/sh
# Lists the decision sections that name a text: a setting (`chartNumbers`), a
# key, an action (`chartKind`), or a word. Read one section after it with
# scripts/doc-section.sh <file> '<heading>'. The search ignores case and skips
# docs/decisions/archive/, which holds the decisions replaced completely. The
# sections whose heading names the text come first.
#
# Usage: scripts/decisions-for.sh [--list] <text>...
#   --list  print "<file><TAB><heading><TAB><text>" lines for other scripts.

set -eu
cd "$(dirname "$0")/.."

list=
if [ "${1:-}" = --list ]; then
  list=1
  shift
fi
if [ $# -eq 0 ] || [ "${1#-}" != "$1" ]; then
  echo "usage: scripts/decisions-for.sh [--list] <text>..." >&2
  exit 2
fi

for text in "$@"; do
  found=$(awk -v text="$text" -v list="$list" '
    function flush() {
      if (count == 0 && !named) return
      order = named ? 0 : 1
      if (list) { printf "%d\t%s\t%s\t%s\n", order, file, heading, text; return }
      note = count (count == 1 ? " line" : " lines") (partly ? ", partly replaced" : "")
      if (count == 0) sample = "(heading only)"
      printf "%d\t%s \"%s\" (%s): %s\n", order, file, heading, note, sample
    }
    FNR == 1 { flush(); file = FILENAME; heading = ""; count = 0; partly = 0; named = 0 }
    /^## / {
      flush(); heading = substr($0, 4); count = 0; partly = 0
      named = index(tolower(heading), tolower(text)) > 0
      next
    }
    heading == "" { next }
    /^Partly replaced by / { partly = 1 }
    index(tolower($0), tolower(text)) {
      if (count++ == 0) {
        sample = $0
        sub(/^[ \t]+/, "", sample)
        if (length(sample) > 100) sample = substr(sample, 1, 100) "…"
      }
    }
    END { flush() }
  ' docs/decisions/*.md | sort -s -n -k1,1 | cut -f2-)
  if [ -n "$found" ]; then
    printf '%s\n' "$found"
  elif [ -z "$list" ]; then
    echo "decisions-for: no decision names $text"
  fi
done
