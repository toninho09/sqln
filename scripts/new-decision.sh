#!/bin/sh
# Add a new decision at the top of an area file of docs/decisions/, with the date
# of today and an empty table, then write the index docs/DECISIONS.md again.
# Replace each TODO of the new section: scripts/decisions-index.sh --check fails
# while one stays.
#
# Usage: scripts/new-decision.sh <area> "<title>" [--partly "<older heading>"]
#   <area>    the area file without ".md", for example results-and-grid.
#   <title>   the title of the decision, without the date.
#   --partly  add "Partly replaced by" with a link to the new decision under the
#             older heading (its full text with the date) of any area file.

set -eu
cd "$(dirname "$0")/.."

usage() { echo "usage: scripts/new-decision.sh <area> \"<title>\" [--partly \"<older heading>\"]" >&2; exit 2; }
[ $# -eq 2 ] || [ $# -eq 4 ] || usage
area=$1 title=$2 older=
if [ $# -eq 4 ]; then
  [ "$3" = --partly ] || usage
  older=$4
fi

dir=docs/decisions
file=$dir/$area.md
case $area in
  */* | *-[0-9] | *-[0-9][0-9] | '') file= ;;
esac
if [ -z "$file" ] || [ ! -f "$file" ]; then
  echo "new-decision: no area \"$area\". The areas:" >&2
  for f in "$dir"/*.md; do
    name=${f##*/}; name=${name%.md}
    case $name in *-[0-9] | *-[0-9][0-9]) ;; *) echo "  $name" >&2 ;; esac
  done
  exit 1
fi
[ -n "$title" ] || usage

heading="$title — $(date +%F)"
if grep -n -F -x "## $heading" "$dir"/*.md >/dev/null 2>&1; then
  echo "new-decision: a decision \"$heading\" already exists" >&2
  exit 1
fi

# The anchor of a heading, with the rule of scripts/decisions-index.sh.
slug() { printf '%s\n' "$1" | awk '{ s = tolower($0); gsub(/[^a-z0-9 _-]/, "", s); gsub(/ /, "-", s); print s }'; }

older_file=
if [ -n "$older" ]; then
  older_file=$(grep -l -F -x "## $older" "$dir"/*.md 2>/dev/null | head -n 1 || true)
  if [ -z "$older_file" ]; then
    echo "new-decision: no heading \"## $older\" in $dir/*.md" >&2
    exit 1
  fi
fi

tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT

# Insert the new section before the first decision heading, or at the end.
awk -v heading="$heading" '
  function section() {
    print "## " heading
    print ""
    print "TODO: why: the problem and what the owner asked, in 1 to 3 sentences."
    print ""
    print "| Point | Approved decision | Rejected | Reason |"
    print "|---|---|---|---|"
    print "| TODO | | | |"
    print ""
    done = 1
  }
  !done && /^## / { section() }
  { print }
  END { if (!done) { print ""; section() } }
' "$file" > "$tmp"
cat "$tmp" > "$file"

if [ -n "$older_file" ]; then
  if [ "$older_file" = "$file" ]; then
    link="#$(slug "$heading")"
  else
    link="$area.md#$(slug "$heading")"
  fi
  entry="[$heading]($link)"
  # Under the older heading: extend its line "Partly replaced by …", or add one.
  awk -v older="## $older" -v entry="$entry" '
    state == 1 && /^Partly replaced by / { sub(/\.$/, ""); print $0 ", " entry "."; state = 2; next }
    state == 1 && /^$/ { print; next }
    state == 1 { print "Partly replaced by " entry "."; print ""; print; state = 2; next }
    { print }
    $0 == older && state == 0 { state = 1 }
  ' "$older_file" > "$tmp"
  cat "$tmp" > "$older_file"
fi

scripts/decisions-index.sh
line=$(grep -n -F -x "## $heading" "$file" | cut -d: -f1)
echo "$file:$line: $heading"
[ -z "$older_file" ] || echo "$older_file: Partly replaced by the new decision"
echo "Replace each TODO, then run scripts/check-doc-links.sh."
