#!/bin/sh
# Fail if a Markdown link points to a file that does not exist, or to an anchor
# that no heading of the target file makes, so a moved or split document never
# leaves a broken link behind.
#
# The check reads the links of the Markdown files of the repository, outside
# book/ (its copies are built), and skips web links. An anchor follows the
# GitHub rule: lower case, without punctuation, spaces as hyphens, and -1, -2
# after a repeated heading.
# Usage: scripts/check-doc-links.sh

set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

git ls-files --cached --others --exclude-standard | grep -v '^book/' > "$tmp/files"
grep '\.md$' "$tmp/files" > "$tmp/docs"

# Each line: file, a tab, and an anchor of one of its headings.
while IFS= read -r doc; do
  [ -f "$doc" ] || continue
  awk -v doc="$doc" '
    /^```/ { fence = !fence; next }
    fence || !/^#+ / { next }
    {
      s = tolower($0)
      sub(/^#+ /, "", s)
      gsub(/[^a-z0-9 _-]/, "", s)
      gsub(/ /, "-", s)
      n = seen[s]++
      print doc "\t" (n ? s "-" n : s)
    }' "$doc"
done < "$tmp/docs" > "$tmp/anchors"

# Each line: file, a tab, the line number, a tab, and the link target.
while IFS= read -r doc; do
  [ -f "$doc" ] || continue
  awk -v doc="$doc" '
    /^```/ { fence = !fence; next }
    fence { next }
    {
      line = $0
      gsub(/`[^`]*`/, "", line)
      while (match(line, /\]\([^)]*\)/)) {
        t = substr(line, RSTART + 2, RLENGTH - 3)
        line = substr(line, RSTART + RLENGTH)
        sub(/^[[:space:]]+/, "", t)
        sub(/[[:space:]]+$/, "", t)
        if (t ~ /^</) {
          t = substr(t, 2)
          sub(/>.*$/, "", t)
        } else {
          sub(/[[:space:]].*$/, "", t)
        }
        if (t != "" && t !~ /^[a-z]+:/ && t !~ /^\//) print doc "\t" NR "\t" t
      }
    }' "$doc"
done < "$tmp/docs" > "$tmp/links"

awk -F '\t' '
  FILENAME == ARGV[1] { exists[$0] = 1; next }
  FILENAME == ARGV[2] { anchor[$1 "#" $2] = 1; next }
  {
    raw = $3; frag = ""
    i = index(raw, "#")
    if (i) { frag = urldecode(substr(raw, i + 1)); raw = substr(raw, 1, i - 1) }
    target = urldecode(raw)
    if (target == "") path = $1
    else {
      dir = $1; sub(/[^\/]*$/, "", dir)
      path = normalize(dir target)
    }
    if (!(path in exists) && !isdir(path)) { print $1 ":" $2 ": " $3 " does not exist"; bad = 1; next }
    if (frag != "" && path ~ /\.md$/ && !((path "#" frag) in anchor)) {
      print $1 ":" $2 ": " $3 " has no such heading"; bad = 1
    }
  }
  function hex(c) {
    return index("0123456789ABCDEF", toupper(c)) - 1
  }
  function urldecode(s,   out, i, a, b) {
    out = ""
    for (i = 1; i <= length(s); i++) {
      if (substr(s, i, 1) == "%" && i + 2 <= length(s)) {
        a = hex(substr(s, i + 1, 1)); b = hex(substr(s, i + 2, 1))
        if (a >= 0 && b >= 0) {
          out = out sprintf("%c", a * 16 + b)
          i += 2
          continue
        }
      }
      out = out substr(s, i, 1)
    }
    return out
  }
  function isdir(p,   f) {
    sub(/\/$/, "", p)
    for (f in exists) if (index(f, p "/") == 1) return 1
    return 0
  }
  function normalize(p,   n, parts, out, k, i) {
    n = split(p, parts, "/"); k = 0
    for (i = 1; i <= n; i++) {
      if (parts[i] == "" || parts[i] == ".") continue
      if (parts[i] == ".." && k > 0) { k--; continue }
      out[++k] = parts[i]
    }
    p = ""
    for (i = 1; i <= k; i++) p = p (i > 1 ? "/" : "") out[i]
    return p
  }
  END { exit bad }
' "$tmp/files" "$tmp/anchors" "$tmp/links" > "$tmp/bad" || {
  sed 's/^/check-doc-links: /' "$tmp/bad" >&2
  exit 1
}
